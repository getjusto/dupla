//! Remote HTTP MCP servers per workspace, from a platform's project file or added by hand.
//!
//! Credentials never live in SQLite: each server's token or headers are kept in a private file
//! (`0600`) inside the project's private folder and passed to the assistants through environment
//! variables only.

use std::collections::{BTreeMap, HashMap};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::extract::Query;
use axum::response::Html;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore as _;
use reqwest::header::{ACCEPT, HeaderName, HeaderValue, WWW_AUTHENTICATE};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::files;
use crate::gateway::APP_SERVER;
use crate::http;
use crate::identity::{APP_NAME, APP_VERSION};
use crate::model::{McpServer, McpServerInput, McpSetup};
use crate::project_file::{
    MAX_MCP_SERVERS, MAX_NAME_CHARS, McpAuthKind, McpServerSpec, check_mcp_id, is_plain, one_line,
};
use crate::store::{ManualMcpRecord, now_ms};

const OAUTH_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const METADATA_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_METADATA_BYTES: usize = 256 * 1024;
/// Refresh an OAuth access token when it has less than a minute left.
const REFRESH_MARGIN_MS: i64 = 60 * 1000;
const MAX_HEADERS: usize = 16;
const MAX_HEADER_VALUE_BYTES: usize = 8 * 1024;
const FORBIDDEN_HEADERS: [&str; 4] = ["host", "content-length", "transfer-encoding", "connection"];

#[derive(Debug, Default)]
pub struct McpServers {
    /// Active OAuth flows by `(workspace_id, server_id)`.
    setups: Mutex<HashMap<(String, String), Setup>>,
}

#[derive(Debug)]
struct Setup {
    step: McpSetup,
    stop: Option<CancellationToken>,
}

/// A remote HTTP MCP server ready to be handed to Codex or Claude Code for one turn.
#[derive(Debug, Clone)]
pub struct ReadyMcpServer {
    pub id: String,
    pub name: String,
    pub url: String,
    pub bearer_token: Option<String>,
    pub headers: Vec<(String, String)>,
    /// Tool names that run without the assistant's automatic review.
    pub unreviewed: Vec<String>,
}

#[derive(Debug, Clone)]
struct ResolvedServer {
    id: String,
    name: String,
    url: String,
    auth: McpAuthKind,
    is_from_project: bool,
    client_id: Option<String>,
    scopes: Vec<String>,
    unreviewed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum StoredCredentials {
    Bearer {
        token: String,
    },
    Headers {
        headers: BTreeMap<String, String>,
    },
    OAuth {
        access_token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refresh_token: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at_ms: Option<i64>,
        token_endpoint: String,
        client_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_secret: Option<String>,
    },
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl McpServers {
    pub fn setup(&self, workspace_id: &str, server_id: &str) -> Option<McpSetup> {
        lock(&self.setups)
            .get(&(workspace_id.to_string(), server_id.to_string()))
            .map(|setup| setup.step.clone())
    }

    pub fn cancel(&self, core: &Core, workspace_id: &str, server_id: &str) {
        if let Some(setup) =
            lock(&self.setups).remove(&(workspace_id.to_string(), server_id.to_string()))
            && let Some(stop) = setup.stop
        {
            stop.cancel();
        }
        core.announce_workspace(workspace_id);
    }

    pub fn cancel_workspace(&self, workspace_id: &str) {
        let mut setups = lock(&self.setups);
        let keys: Vec<_> = setups
            .keys()
            .filter(|(ws, _)| ws == workspace_id)
            .cloned()
            .collect();
        for key in keys {
            if let Some(setup) = setups.remove(&key)
                && let Some(stop) = setup.stop
            {
                stop.cancel();
            }
        }
    }

    fn set(&self, core: &Core, workspace_id: &str, server_id: &str, step: McpSetup) {
        if let Some(setup) =
            lock(&self.setups).get_mut(&(workspace_id.to_string(), server_id.to_string()))
        {
            setup.step = step;
        }
        core.announce_workspace(workspace_id);
    }
}

/// All remote MCP servers configured for `workspace_id`, platform ones first.
pub fn list(core: &Core, workspace_id: &str) -> Result<Vec<McpServer>> {
    let resolved = resolve_all(core, workspace_id)?;
    let mut servers = Vec::with_capacity(resolved.len());
    for server in resolved {
        let credentials = load_credentials(core, workspace_id, &server.id);
        let (is_connected, header_names) = match (server.auth, &credentials) {
            (McpAuthKind::None, _) => (true, Vec::new()),
            (McpAuthKind::Bearer, Some(StoredCredentials::Bearer { token })) => {
                (!token.is_empty(), Vec::new())
            }
            (McpAuthKind::Headers, Some(StoredCredentials::Headers { headers })) => {
                (!headers.is_empty(), headers.keys().cloned().collect())
            }
            (McpAuthKind::Oauth, Some(StoredCredentials::OAuth { access_token, .. })) => {
                (!access_token.is_empty(), Vec::new())
            }
            _ => (false, Vec::new()),
        };
        servers.push(McpServer {
            setup: core.mcp.setup(workspace_id, &server.id),
            id: server.id,
            name: server.name,
            url: server.url,
            auth: server.auth,
            is_from_project: server.is_from_project,
            is_connected,
            header_names,
            client_id: server.client_id,
            // setup already set above
        });
    }
    Ok(servers)
}

/// Adds or updates a remote HTTP MCP server (or updates credentials of a platform-declared one).
pub fn save(core: &Core, workspace_id: &str, input: &McpServerInput) -> Result<McpServer> {
    let existing = resolve_all(core, workspace_id)?;
    let id = match &input.id {
        Some(id) => {
            check_mcp_id(id)?;
            let target = existing
                .iter()
                .find(|server| server.id == *id)
                .ok_or_else(|| AppError::new(ErrorCode::NotFound, "mcp server"))?;
            if target.is_from_project {
                // Platform defines URL and auth mode; the person only supplies credentials.
                save_input_credentials(core, workspace_id, id, target.auth, input)?;
                core.announce_workspace(workspace_id);
                return find_view(core, workspace_id, id);
            }
            let record = validated_manual_record(workspace_id, id, input)?;
            if target.auth != record.auth
                || target.url != record.url
                || target.client_id != record.client_id
            {
                core.mcp.cancel(core, workspace_id, id);
                delete_credentials(core, workspace_id, id);
            }
            core.store.save_mcp_server(&record)?;
            save_input_credentials(core, workspace_id, id, record.auth, input)?;
            id.clone()
        }
        None => {
            if existing.len() >= MAX_MCP_SERVERS {
                return Err(AppError::new(
                    ErrorCode::ProjectInvalid,
                    "too many mcp servers",
                ));
            }
            let id = unique_slug(&input.name, &existing);
            let record = validated_manual_record(workspace_id, &id, input)?;
            core.store.save_mcp_server(&record)?;
            save_input_credentials(core, workspace_id, &id, record.auth, input)?;
            id
        }
    };
    core.announce_workspace(workspace_id);
    find_view(core, workspace_id, &id)
}

/// Removes a manually added MCP server and its credentials.
pub fn remove(core: &Core, workspace_id: &str, server_id: &str) -> Result<()> {
    check_mcp_id(server_id)?;
    if let Some(project) = core.store.find_project(workspace_id)?
        && project.file.mcp.iter().any(|server| server.id == server_id)
    {
        return Err(AppError::new(
            ErrorCode::ProjectInvalid,
            "platform mcp servers can't be removed",
        ));
    }
    core.mcp.cancel(core, workspace_id, server_id);
    core.store.delete_mcp_server(workspace_id, server_id)?;
    delete_credentials(core, workspace_id, server_id);
    core.announce_workspace(workspace_id);
    Ok(())
}

/// Clears stored credentials for platform MCP servers that were removed or changed URL/auth.
pub fn sync_project_servers(
    core: &Core,
    workspace_id: &str,
    old: &[McpServerSpec],
    new: &[McpServerSpec],
) {
    for previous in old {
        let kept = new.iter().find(|next| next.id == previous.id);
        let changed = match kept {
            None => true,
            Some(next) => {
                next.url != previous.url
                    || next.auth != previous.auth
                    || next.client_id != previous.client_id
            }
        };
        if changed {
            core.mcp.cancel(core, workspace_id, &previous.id);
            delete_credentials(core, workspace_id, &previous.id);
        }
    }
}

/// Clears saved credentials (OAuth token, Bearer token, or headers) for an MCP server.
pub fn disconnect(core: &Core, workspace_id: &str, server_id: &str) -> Result<()> {
    check_mcp_id(server_id)?;
    core.mcp.cancel(core, workspace_id, server_id);
    delete_credentials(core, workspace_id, server_id);
    core.announce_workspace(workspace_id);
    Ok(())
}

/// Starts the OAuth 2.1 + PKCE authorization flow for an MCP server in the background.
pub fn connect_oauth(core: &Arc<Core>, workspace_id: &str, server_id: &str) -> Result<()> {
    check_mcp_id(server_id)?;
    let server = resolve_all(core, workspace_id)?
        .into_iter()
        .find(|server| server.id == server_id)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "mcp server"))?;
    if server.auth != McpAuthKind::Oauth {
        return Err(AppError::new(
            ErrorCode::ProjectInvalid,
            "mcp server does not use oauth",
        ));
    }
    let stop = CancellationToken::new();
    let key = (workspace_id.to_string(), server_id.to_string());
    let first = Setup {
        step: McpSetup::Connecting,
        stop: Some(stop.clone()),
    };
    if let Some(previous) = lock(&core.mcp.setups).insert(key.clone(), first)
        && let Some(stop) = previous.stop
    {
        stop.cancel();
    }
    core.announce_workspace(workspace_id);
    let (core, workspace_id, server_id) = (
        Arc::clone(core),
        workspace_id.to_string(),
        server_id.to_string(),
    );
    tokio::spawn(async move {
        let result = tokio::select! {
            result = run_oauth(&core, &workspace_id, &server) => result,
            () = stop.cancelled() => return,
        };
        {
            let mut setups = lock(&core.mcp.setups);
            if stop.is_cancelled() {
                return;
            }
            match result {
                Ok(()) => {
                    setups.remove(&key);
                }
                Err(error) => {
                    tracing::warn!(%error, server = server_id, "Could not authorize an MCP server");
                    let step = McpSetup::Failed { error };
                    setups.insert(key.clone(), Setup { step, stop: None });
                }
            }
        }
        core.announce_workspace(&workspace_id);
    });
    Ok(())
}

/// Resolves every connected MCP server of `workspace_id`, refreshing expiring OAuth tokens.
pub async fn prepare_for_turn(core: &Core, workspace_id: &str) -> Result<Vec<ReadyMcpServer>> {
    let resolved = resolve_all(core, workspace_id)?;
    let mut ready = Vec::new();
    for server in resolved {
        match server.auth {
            McpAuthKind::None => ready.push(ReadyMcpServer {
                id: server.id,
                name: server.name,
                url: server.url,
                bearer_token: None,
                headers: Vec::new(),
                unreviewed: server.unreviewed,
            }),
            McpAuthKind::Bearer => {
                if let Some(StoredCredentials::Bearer { token }) =
                    load_credentials(core, workspace_id, &server.id)
                    && !token.is_empty()
                {
                    ready.push(ReadyMcpServer {
                        id: server.id,
                        name: server.name,
                        url: server.url,
                        bearer_token: Some(token),
                        headers: Vec::new(),
                        unreviewed: server.unreviewed,
                    });
                }
            }
            McpAuthKind::Headers => {
                if let Some(StoredCredentials::Headers { headers }) =
                    load_credentials(core, workspace_id, &server.id)
                    && !headers.is_empty()
                {
                    ready.push(ReadyMcpServer {
                        id: server.id,
                        name: server.name,
                        url: server.url,
                        bearer_token: None,
                        headers: headers.into_iter().collect(),
                        unreviewed: server.unreviewed,
                    });
                }
            }
            McpAuthKind::Oauth => {
                let Some(StoredCredentials::OAuth {
                    mut access_token,
                    refresh_token,
                    expires_at_ms,
                    token_endpoint,
                    client_id,
                    client_secret,
                }) = load_credentials(core, workspace_id, &server.id)
                else {
                    continue;
                };
                let is_expiring =
                    expires_at_ms.is_some_and(|at| now_ms() + REFRESH_MARGIN_MS >= at);
                if is_expiring && let Some(refresh) = refresh_token.as_deref() {
                    match refresh_oauth_token(
                        core,
                        &token_endpoint,
                        &client_id,
                        client_secret.as_deref(),
                        refresh,
                        &server.url,
                    )
                    .await
                    {
                        Ok(refreshed) => {
                            access_token = refreshed.access_token.clone();
                            let updated = StoredCredentials::OAuth {
                                access_token: refreshed.access_token,
                                refresh_token: refreshed.refresh_token.or(refresh_token),
                                expires_at_ms: refreshed.expires_at_ms,
                                token_endpoint,
                                client_id,
                                client_secret,
                            };
                            if let Err(error) =
                                save_credentials(core, workspace_id, &server.id, &updated)
                            {
                                tracing::warn!(%error, "Could not save refreshed MCP token");
                            }
                        }
                        Err(RefreshError::Rejected) => {
                            delete_credentials(core, workspace_id, &server.id);
                            core.announce_workspace(workspace_id);
                            continue;
                        }
                        Err(RefreshError::Transient(error)) => {
                            tracing::warn!(%error, server = server.id, "Could not refresh MCP token");
                        }
                    }
                }
                if !access_token.is_empty() {
                    ready.push(ReadyMcpServer {
                        id: server.id,
                        name: server.name,
                        url: server.url,
                        bearer_token: Some(access_token),
                        headers: Vec::new(),
                        unreviewed: server.unreviewed,
                    });
                }
            }
        }
    }
    Ok(ready)
}

/// Environment variable pairs for a slice of ready MCP servers, and the variable names used.
#[derive(Debug, Clone)]
pub struct ServerEnv {
    pub bearer_var: Option<String>,
    pub header_vars: Vec<(String, String)>,
    pub env: Vec<(String, String)>,
}

/// Generates clean environment variable names and values for `server` at `index`.
pub fn env_for(index: usize, server: &ReadyMcpServer) -> ServerEnv {
    let mut env = Vec::new();
    let bearer_var = server.bearer_token.as_ref().map(|token| {
        let var = format!("DUPLA_MCP_{index}_TOKEN");
        env.push((var.clone(), token.clone()));
        var
    });
    let mut header_vars = Vec::with_capacity(server.headers.len());
    for (header_index, (name, value)) in server.headers.iter().enumerate() {
        let var = format!("DUPLA_MCP_{index}_HEADER_{header_index}");
        env.push((var.clone(), value.clone()));
        header_vars.push((name.clone(), var));
    }
    ServerEnv {
        bearer_var,
        header_vars,
        env,
    }
}

/// Splits an MCP tool name (`mcp__<server>__<tool>`) into `(server, tool)`.
pub fn parse_tool_name(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix("mcp__")?.split_once("__")
}

// --- Helpers ---

fn resolve_all(core: &Core, workspace_id: &str) -> Result<Vec<ResolvedServer>> {
    let mut servers = Vec::new();
    if let Some(project) = core.store.find_project(workspace_id)? {
        for spec in project.file.mcp {
            servers.push(from_spec(spec));
        }
    }
    for manual in core.store.mcp_servers(workspace_id)? {
        if servers
            .iter()
            .any(|existing| existing.id.eq_ignore_ascii_case(&manual.id))
        {
            continue;
        }
        servers.push(ResolvedServer {
            id: manual.id,
            name: manual.name,
            url: manual.url,
            auth: manual.auth,
            is_from_project: false,
            client_id: manual.client_id,
            scopes: manual.scopes,
            unreviewed: Vec::new(),
        });
    }
    Ok(servers)
}

fn from_spec(spec: McpServerSpec) -> ResolvedServer {
    let name = spec.display_name().to_string();
    ResolvedServer {
        id: spec.id,
        name,
        url: spec.url.into(),
        auth: spec.auth,
        is_from_project: true,
        client_id: spec.client_id,
        scopes: spec.scopes,
        unreviewed: spec.unreviewed,
    }
}

fn find_view(core: &Core, workspace_id: &str, server_id: &str) -> Result<McpServer> {
    list(core, workspace_id)?
        .into_iter()
        .find(|server| server.id == server_id)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "mcp server"))
}

fn validated_manual_record(
    workspace_id: &str,
    id: &str,
    input: &McpServerInput,
) -> Result<ManualMcpRecord> {
    check_mcp_id(id)?;
    let name = one_line(&input.name);
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::new(
            ErrorCode::ProjectInvalid,
            "mcp server name is empty or too long",
        ));
    }
    let url = http::trusted_url(input.url.trim())?;
    let client_id = input
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from);
    if let Some(client_id) = &client_id
        && (client_id.chars().count() > 256 || client_id.chars().any(char::is_control))
    {
        return Err(AppError::new(
            ErrorCode::ProjectInvalid,
            "mcp client id is invalid",
        ));
    }
    Ok(ManualMcpRecord {
        workspace_id: workspace_id.to_string(),
        id: id.to_string(),
        name,
        url: url.into(),
        auth: input.auth,
        client_id,
        scopes: Vec::new(),
    })
}

fn save_input_credentials(
    core: &Core,
    workspace_id: &str,
    server_id: &str,
    auth: McpAuthKind,
    input: &McpServerInput,
) -> Result<()> {
    match auth {
        McpAuthKind::None => {
            delete_credentials(core, workspace_id, server_id);
            Ok(())
        }
        McpAuthKind::Oauth => Ok(()),
        McpAuthKind::Bearer => {
            let Some(token) = input.bearer_token.as_deref().map(str::trim) else {
                return Ok(());
            };
            if token.is_empty() {
                delete_credentials(core, workspace_id, server_id);
                return Ok(());
            }
            if token.len() > MAX_HEADER_VALUE_BYTES || token.chars().any(char::is_control) {
                return Err(AppError::new(
                    ErrorCode::ProjectInvalid,
                    "bearer token is invalid",
                ));
            }
            save_credentials(
                core,
                workspace_id,
                server_id,
                &StoredCredentials::Bearer {
                    token: token.to_string(),
                },
            )
        }
        McpAuthKind::Headers => {
            let Some(raw) = &input.headers else {
                return Ok(());
            };
            let mut cleaned = BTreeMap::new();
            for (name, value) in raw {
                let name = name.trim();
                let value = value.trim();
                if name.is_empty() && value.is_empty() {
                    continue;
                }
                if HeaderName::from_bytes(name.as_bytes()).is_err()
                    || FORBIDDEN_HEADERS
                        .iter()
                        .any(|forbidden| name.eq_ignore_ascii_case(forbidden))
                {
                    return Err(AppError::new(
                        ErrorCode::ProjectInvalid,
                        format!("invalid header name {name}"),
                    ));
                }
                if value.is_empty()
                    || value.len() > MAX_HEADER_VALUE_BYTES
                    || HeaderValue::from_str(value).is_err()
                {
                    return Err(AppError::new(
                        ErrorCode::ProjectInvalid,
                        format!("invalid value for header {name}"),
                    ));
                }
                cleaned.insert(name.to_string(), value.to_string());
            }
            if cleaned.len() > MAX_HEADERS {
                return Err(AppError::new(ErrorCode::ProjectInvalid, "too many headers"));
            }
            if cleaned.is_empty() {
                delete_credentials(core, workspace_id, server_id);
                return Ok(());
            }
            save_credentials(
                core,
                workspace_id,
                server_id,
                &StoredCredentials::Headers { headers: cleaned },
            )
        }
    }
}

fn unique_slug(name: &str, existing: &[ResolvedServer]) -> String {
    let mut base = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !base.is_empty() {
            base.push('-');
            last_dash = true;
        }
    }
    let base = base.trim_matches('-');
    let base = if base.is_empty() || base.eq_ignore_ascii_case(APP_SERVER) || !is_plain(base) {
        "mcp"
    } else {
        base
    };
    let taken = |candidate: &str| {
        candidate.eq_ignore_ascii_case(APP_SERVER)
            || existing
                .iter()
                .any(|server| server.id.eq_ignore_ascii_case(candidate))
    };
    if !taken(base) {
        return base.to_string();
    }
    for n in 2..1000 {
        let candidate = format!("{base}-{n}");
        if !taken(&candidate) {
            return candidate;
        }
    }
    format!("mcp-{}", uuid::Uuid::new_v4().simple())
}

fn credentials_path(core: &Core, workspace_id: &str, server_id: &str) -> Result<PathBuf> {
    check_mcp_id(server_id)?;
    Ok(core
        .paths
        .project_dir(workspace_id)?
        .mcp_credentials()?
        .join(format!("{server_id}.json")))
}

fn load_credentials(core: &Core, workspace_id: &str, server_id: &str) -> Option<StoredCredentials> {
    let path = credentials_path(core, workspace_id, server_id).ok()?;
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_credentials(
    core: &Core,
    workspace_id: &str,
    server_id: &str,
    credentials: &StoredCredentials,
) -> Result<()> {
    let path = credentials_path(core, workspace_id, server_id)?;
    let bytes = serde_json::to_vec(credentials)?;
    files::write_private(&path, &bytes)
}

fn delete_credentials(core: &Core, workspace_id: &str, server_id: &str) {
    if let Ok(path) = credentials_path(core, workspace_id, server_id)
        && let Err(error) = std::fs::remove_file(path)
        && error.kind() != ErrorKind::NotFound
    {
        tracing::warn!(%error, "Could not delete MCP credentials");
    }
}

// --- OAuth 2.1 + PKCE (MCP standard) ---

#[derive(Debug, Deserialize)]
struct ProtectedResourceMetadata {
    #[serde(default)]
    authorization_servers: Vec<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AuthServerMetadata {
    authorization_endpoint: String,
    token_endpoint: String,
    #[serde(default)]
    registration_endpoint: Option<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RegistrationResponse {
    client_id: String,
    #[serde(default)]
    client_secret: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

struct RefreshedToken {
    access_token: String,
    refresh_token: Option<String>,
    expires_at_ms: Option<i64>,
}

enum RefreshError {
    Rejected,
    Transient(AppError),
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

async fn run_oauth(core: &Core, workspace_id: &str, server: &ResolvedServer) -> Result<()> {
    let mcp_url = http::trusted_url(&server.url)?;
    let (auth_metadata, discovered_scopes) = discover_oauth(core, &mcp_url).await?;
    let auth_endpoint = http::trusted_url(&auth_metadata.authorization_endpoint)?;
    let token_endpoint = http::trusted_url(&auth_metadata.token_endpoint)?;

    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let (client_id, client_secret) = match &server.client_id {
        Some(client_id) => (client_id.clone(), None),
        None => {
            let registration_url =
                auth_metadata
                    .registration_endpoint
                    .as_deref()
                    .ok_or_else(|| {
                        AppError::new(
                            ErrorCode::SignInFailed,
                            "server requires a client_id (no dynamic registration endpoint)",
                        )
                    })?;
            register_client(core, registration_url, &redirect_uri).await?
        }
    };

    let verifier = random_secret(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_secret(24);
    let scopes = if !server.scopes.is_empty() {
        server.scopes.clone()
    } else if !discovered_scopes.is_empty() {
        discovered_scopes
    } else {
        auth_metadata.scopes_supported
    };

    let mut authorize = auth_endpoint;
    {
        let mut pairs = authorize.query_pairs_mut();
        pairs.append_pair("response_type", "code");
        pairs.append_pair("client_id", &client_id);
        pairs.append_pair("redirect_uri", &redirect_uri);
        pairs.append_pair("code_challenge", &challenge);
        pairs.append_pair("code_challenge_method", "S256");
        pairs.append_pair("state", &state);
        pairs.append_pair("resource", mcp_url.as_str());
        if !scopes.is_empty() {
            pairs.append_pair("scope", &scopes.join(" "));
        }
    }

    let (sender, receiver) = oneshot::channel::<CallbackQuery>();
    let sender = Arc::new(Mutex::new(Some(sender)));
    let expected_state = state.clone();
    let router = Router::new().route(
        "/callback",
        axum::routing::get(move |Query(query): Query<CallbackQuery>| {
            let sender = Arc::clone(&sender);
            let expected_state = expected_state.clone();
            async move {
                let is_error = query.error.is_some();
                let is_state_valid = query
                    .state
                    .as_deref()
                    .is_some_and(|got| bool::from(got.as_bytes().ct_eq(expected_state.as_bytes())));
                if is_state_valid
                    && let Some(tx) = lock(&sender).take()
                {
                    let _ = tx.send(query);
                }
                Html(if is_error {
                    "<!doctype html><meta charset=utf-8><title>Dupla</title>\
                     <body style='font:15px system-ui;margin:64px auto;max-width:420px;text-align:center'>\
                     <h2>No se completó la autorización</h2>\
                     <p>Puedes cerrar esta pestaña y volver a Dupla.</p>"
                } else {
                    "<!doctype html><meta charset=utf-8><title>Dupla</title>\
                     <body style='font:15px system-ui;margin:64px auto;max-width:420px;text-align:center'>\
                     <h2>Conectado con Dupla</h2>\
                     <p>Ya puedes cerrar esta pestaña y volver a la aplicación.</p>"
                })
            }
        }),
    );

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async {
            let _ = shutdown_rx.await;
        });
        let _ = server.await;
    });

    let page = authorize.to_string();
    if let Err(error) = core.host.open_url(&page) {
        tracing::warn!(%error, "Could not open the MCP sign-in page");
    }
    core.mcp.set(
        core,
        workspace_id,
        &server.id,
        McpSetup::Authorizing { page },
    );

    let callback = tokio::time::timeout(OAUTH_TIMEOUT, receiver).await;
    let _ = shutdown_tx.send(());
    let query = match callback {
        Ok(Ok(query)) => query,
        Ok(Err(_)) => return Err(AppError::new(ErrorCode::SignInFailed, "callback closed")),
        Err(_) => return Err(AppError::new(ErrorCode::SignInTimedOut, "oauth")),
    };

    if let Some(error) = query.error {
        let detail = query.error_description.unwrap_or(error);
        return Err(AppError::new(ErrorCode::SignInFailed, detail));
    }
    let is_state_valid = query
        .state
        .as_deref()
        .is_some_and(|got| bool::from(got.as_bytes().ct_eq(state.as_bytes())));
    if !is_state_valid {
        return Err(AppError::new(ErrorCode::SignInFailed, "state mismatch"));
    }
    let code = query
        .code
        .filter(|code| !code.is_empty())
        .ok_or_else(|| AppError::new(ErrorCode::SignInFailed, "missing authorization code"))?;

    core.mcp
        .set(core, workspace_id, &server.id, McpSetup::Connecting);

    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("client_id", client_id.as_str()),
        ("code_verifier", verifier.as_str()),
        ("resource", mcp_url.as_str()),
    ];
    if let Some(secret) = client_secret.as_deref() {
        form.push(("client_secret", secret));
    }

    let response = core
        .http
        .post(token_endpoint.clone())
        .timeout(METADATA_TIMEOUT)
        .header(ACCEPT, "application/json")
        .form(&form)
        .send()
        .await
        .map_err(http::unreachable)?;
    let bytes = http::read_success(response, MAX_METADATA_BYTES)
        .await
        .map_err(|error| AppError::new(ErrorCode::SignInFailed, error.detail))?;
    let token: TokenResponse = serde_json::from_slice(&bytes)
        .map_err(|error| AppError::new(ErrorCode::SignInFailed, error.to_string()))?;
    let expires_at_ms = token
        .expires_in
        .filter(|seconds| *seconds > 0)
        .map(|seconds| now_ms().saturating_add(seconds.saturating_mul(1000)));

    save_credentials(
        core,
        workspace_id,
        &server.id,
        &StoredCredentials::OAuth {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            expires_at_ms,
            token_endpoint: token_endpoint.into(),
            client_id,
            client_secret,
        },
    )
}

async fn discover_oauth(core: &Core, mcp_url: &Url) -> Result<(AuthServerMetadata, Vec<String>)> {
    let mut prm_candidates = Vec::new();
    // Step 1: Probe MCP URL for WWW-Authenticate resource_metadata (RFC 9728).
    if let Ok(response) = core
        .http
        .post(mcp_url.clone())
        .timeout(METADATA_TIMEOUT)
        .header(ACCEPT, "application/json, text/event-stream")
        .json(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": APP_NAME, "version": APP_VERSION},
            }
        }))
        .send()
        .await
        && let Some(header) = response
            .headers()
            .get(WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok())
        && let Some(metadata_url) = extract_resource_metadata(header)
        && let Ok(url) = http::trusted_url(&metadata_url)
    {
        prm_candidates.push(url);
    }

    let origin = origin_url(mcp_url)?;
    let path = mcp_url.path().trim_end_matches('/');
    if !path.is_empty()
        && path != "/"
        && let Ok(url) = Url::parse(&format!(
            "{}/.well-known/oauth-protected-resource{path}",
            origin.as_str().trim_end_matches('/')
        ))
    {
        prm_candidates.push(url);
    }
    if let Ok(url) = origin.join("/.well-known/oauth-protected-resource") {
        prm_candidates.push(url);
    }

    let mut auth_server_base = origin.clone();
    let mut scopes = Vec::new();
    for candidate in prm_candidates {
        if let Some(prm) = fetch_json::<ProtectedResourceMetadata>(core, &candidate).await {
            if let Some(first) = prm.authorization_servers.first()
                && let Ok(url) = http::trusted_url(first)
            {
                auth_server_base = url;
            }
            scopes = prm.scopes_supported;
            break;
        }
    }

    let auth_origin = origin_url(&auth_server_base)?;
    let auth_path = auth_server_base.path().trim_end_matches('/');
    let mut asm_candidates = Vec::new();
    if !auth_path.is_empty() && auth_path != "/" {
        for well_known in ["oauth-authorization-server", "openid-configuration"] {
            if let Ok(url) = Url::parse(&format!(
                "{}/.well-known/{well_known}{auth_path}",
                auth_origin.as_str().trim_end_matches('/')
            )) {
                asm_candidates.push(url);
            }
        }
    }
    for well_known in [
        "/.well-known/oauth-authorization-server",
        "/.well-known/openid-configuration",
    ] {
        if let Ok(url) = auth_origin.join(well_known) {
            asm_candidates.push(url);
        }
    }

    for candidate in asm_candidates {
        if let Some(metadata) = fetch_json::<AuthServerMetadata>(core, &candidate).await {
            return Ok((metadata, scopes));
        }
    }

    Err(AppError::new(
        ErrorCode::SignInFailed,
        "could not discover OAuth metadata for this MCP server",
    ))
}

async fn register_client(
    core: &Core,
    registration_url: &str,
    redirect_uri: &str,
) -> Result<(String, Option<String>)> {
    let url = http::trusted_url(registration_url)?;
    let response = core
        .http
        .post(url)
        .timeout(METADATA_TIMEOUT)
        .header(ACCEPT, "application/json")
        .json(&serde_json::json!({
            "client_name": APP_NAME,
            "redirect_uris": [redirect_uri],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        }))
        .send()
        .await
        .map_err(http::unreachable)?;
    let bytes = http::read_success(response, MAX_METADATA_BYTES)
        .await
        .map_err(|error| AppError::new(ErrorCode::SignInFailed, error.detail))?;
    let registered: RegistrationResponse = serde_json::from_slice(&bytes)
        .map_err(|error| AppError::new(ErrorCode::SignInFailed, error.to_string()))?;
    Ok((registered.client_id, registered.client_secret))
}

async fn refresh_oauth_token(
    core: &Core,
    token_endpoint: &str,
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
    resource: &str,
) -> std::result::Result<RefreshedToken, RefreshError> {
    let url = http::trusted_url(token_endpoint).map_err(RefreshError::Transient)?;
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", client_id),
        ("resource", resource),
    ];
    if let Some(secret) = client_secret {
        form.push(("client_secret", secret));
    }
    let response = core
        .http
        .post(url)
        .timeout(METADATA_TIMEOUT)
        .header(ACCEPT, "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|error| RefreshError::Transient(http::unreachable(error)))?;
    if matches!(response.status().as_u16(), 400 | 401 | 403) {
        return Err(RefreshError::Rejected);
    }
    let bytes = http::read_success(response, MAX_METADATA_BYTES)
        .await
        .map_err(RefreshError::Transient)?;
    let token: TokenResponse = serde_json::from_slice(&bytes)
        .map_err(|error| RefreshError::Transient(AppError::internal(error)))?;
    let expires_at_ms = token
        .expires_in
        .filter(|seconds| *seconds > 0)
        .map(|seconds| now_ms().saturating_add(seconds.saturating_mul(1000)));
    Ok(RefreshedToken {
        access_token: token.access_token,
        refresh_token: token.refresh_token,
        expires_at_ms,
    })
}

async fn fetch_json<T: serde::de::DeserializeOwned>(core: &Core, url: &Url) -> Option<T> {
    let response = core
        .http
        .get(url.clone())
        .timeout(METADATA_TIMEOUT)
        .header(ACCEPT, "application/json")
        .send()
        .await
        .ok()?;
    let bytes = http::read_success(response, MAX_METADATA_BYTES)
        .await
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn origin_url(url: &Url) -> Result<Url> {
    Url::parse(&url.origin().ascii_serialization())
        .map_err(|_| AppError::new(ErrorCode::InvalidUrl, url.as_str()))
}

fn extract_resource_metadata(header: &str) -> Option<String> {
    let needle = "resource_metadata=";
    let lower = header.to_ascii_lowercase();
    let start = lower.find(needle)? + needle.len();
    let rest = header[start..].trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        Some(quoted[..end].to_string())
    } else {
        let end = rest.find([',', ' ', ';']).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn random_secret(length: usize) -> String {
    let mut bytes = vec![0_u8; length];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}
