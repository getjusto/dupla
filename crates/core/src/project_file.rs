//! The project file: what a platform publishes for the app to add one of its projects. The
//! person-facing specification is `docs/project-file.md`.

use std::collections::{BTreeMap, HashSet};

use reqwest::StatusCode;
use reqwest::header::{ETAG, IF_NONE_MATCH};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::Url;

use crate::error::{AppError, ErrorCode, Result};
use crate::gateway::APP_SERVER;
use crate::http;

/// The version of the specification the app knows.
const PROTOCOL: u32 = 1;
/// Stands in `cli.env` for the private folder of the program in this project.
pub const HOME_PLACEHOLDER: &str = "{home}";
const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_INSTRUCTIONS_BYTES: usize = 32 * 1024;
const MAX_GUIDE_BYTES: usize = 64 * 1024;
pub const MAX_NAME_CHARS: usize = 80;
const MAX_GUIDES: usize = 30;
const MAX_STARTERS: usize = 4;
const MAX_ENTRIES: usize = 100;
pub const MAX_MCP_SERVERS: usize = 16;
const MAX_SCOPES: usize = 32;
const MAX_CLIENT_ID_CHARS: usize = 256;
const MAX_TOOL_NAME_CHARS: usize = 128;
/// Where macOS keeps its own programs.
const SYSTEM_FOLDERS: [&str; 4] = ["/bin", "/usr/bin", "/sbin", "/usr/sbin"];
/// Programs people have that a project can't replace in its terminal.
const KNOWN_PROGRAMS: [&str; 14] = [
    "brew", "bun", "bunx", "cargo", "claude", "codex", "deno", "docker", "gh", "node", "npm",
    "npx", "pnpm", "yarn",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFile {
    pub protocol: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<Url>,
    /// Where people manage the project in the platform.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin: Option<Url>,
    /// The page that signs the person in to `admin` with the `adminCode` of a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_sign_in: Option<Url>,
    /// The project's public site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<Url>,
    pub provider: Provider,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<Cli>,
    /// Remote HTTP MCP servers exposed by the platform for this project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<McpServerSpec>,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub guides: Vec<Guide>,
    #[serde(default)]
    pub starters: Vec<Starter>,
}

/// The platform that has the project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provider {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<Url>,
}

/// The program that works with the project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cli {
    /// `name@1.2.3` of npm, or the address of a package on the origin of the file.
    pub package: String,
    pub command: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub login: Vec<String>,
    /// The variable where `login` gets the code of the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_code: Option<String>,
    pub status: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logout: Option<Vec<String>>,
    /// Beginnings of commands that run without the assistant's review.
    #[serde(default)]
    pub unreviewed: Vec<Vec<String>>,
}

/// A remote HTTP MCP server declared by a project file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub url: Url,
    #[serde(default)]
    pub auth: McpAuthKind,
    /// Optional static OAuth client ID for servers that don't support Dynamic Client Registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    /// Tool names that run without the assistant's automatic review.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreviewed: Vec<String>,
}

/// How a remote HTTP MCP server authenticates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum McpAuthKind {
    #[default]
    None,
    Oauth,
    Bearer,
    Headers,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub id: String,
    pub title: String,
    /// Tells the assistant when to read it.
    pub description: String,
    pub url: Url,
    /// Its text, once read. A file that brings one is ignored: the address says it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub markdown: String,
}

/// An idea for an empty chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Starter {
    pub title: String,
    pub prompt: String,
}

/// A file as it is now at its address.
#[derive(Debug, Clone)]
pub struct Read {
    pub file: ProjectFile,
    pub etag: Option<String>,
}

fn invalid(detail: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::ProjectInvalid, detail.to_string())
}

/// Reads the project file at `url` with its guides. `None` when it is the one of `etag`.
pub async fn read(client: &reqwest::Client, url: &Url, etag: Option<&str>) -> Result<Option<Read>> {
    let mut request = http::get(client, url);
    if let Some(etag) = etag {
        request = request.header(IF_NONE_MATCH, etag);
    }
    let response = request.send().await.map_err(http::unreachable)?;
    if etag.is_some() && response.status() == StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    if response.status() == StatusCode::NOT_FOUND {
        return Err(AppError::new(ErrorCode::ProjectNotFound, url.as_str()));
    }
    let etag = response
        .headers()
        .get(ETAG)
        .and_then(|etag| etag.to_str().ok())
        .map(String::from);
    let bytes = http::read_success(response, MAX_FILE_BYTES).await?;
    let mut file = ProjectFile::parse(&bytes, url)?;
    let guides = futures_util::future::try_join_all(file.guides.into_iter().map(async |guide| {
        let response = http::get(client, &guide.url).send().await;
        let response = response.map_err(http::unreachable)?;
        let bytes = http::read_success(response, MAX_GUIDE_BYTES).await?;
        let markdown = String::from_utf8(bytes).map_err(invalid)?;
        Ok::<_, AppError>(Guide { markdown, ..guide })
    }));
    file.guides = guides.await?;
    Ok(Some(Read { file, etag }))
}

impl ProjectFile {
    /// `url` is where the file comes from.
    pub fn parse(json: &[u8], url: &Url) -> Result<Self> {
        #[derive(Deserialize)]
        struct Version {
            protocol: u32,
        }
        let version: Version = serde_json::from_slice(json).map_err(invalid)?;
        if version.protocol != PROTOCOL {
            let detail = format!("protocol {}", version.protocol);
            return Err(AppError::new(ErrorCode::ProjectUnsupported, detail));
        }
        let mut file: Self = serde_json::from_slice(json).map_err(invalid)?;
        file.name = one_line(&file.name);
        file.provider.name = one_line(&file.provider.name);
        for server in &mut file.mcp {
            if let Some(name) = &mut server.name {
                *name = one_line(name);
            }
        }
        file.starters.truncate(MAX_STARTERS);
        file.check(url)?;
        Ok(file)
    }

    fn check(&self, url: &Url) -> Result<()> {
        for (field, name) in [("name", &self.name), ("provider.name", &self.provider.name)] {
            if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
                return Err(invalid(format!("{field} is empty or too long")));
            }
        }
        let addresses = [
            &self.logo,
            &self.admin,
            &self.admin_sign_in,
            &self.site,
            &self.provider.url,
        ];
        for address in addresses.into_iter().flatten() {
            http::trusted_url(address.as_str())?;
        }
        if self.instructions.len() > MAX_INSTRUCTIONS_BYTES {
            return Err(invalid("instructions are too long"));
        }
        if self.guides.len() > MAX_GUIDES {
            return Err(invalid("there are too many guides"));
        }
        for guide in &self.guides {
            if !is_plain(&guide.id) || guide.url.origin() != url.origin() {
                let id = &guide.id;
                return Err(invalid(format!("guide {id} has a bad id or address")));
            }
        }
        if self.mcp.len() > MAX_MCP_SERVERS {
            return Err(invalid("there are too many mcp servers"));
        }
        let mut seen_mcp = HashSet::new();
        for server in &self.mcp {
            server.check()?;
            if !seen_mcp.insert(server.id.to_ascii_lowercase()) {
                return Err(invalid(format!("duplicate mcp server id {}", server.id)));
            }
        }
        if let Some(cli) = &self.cli {
            cli.check(url)?;
        }
        Ok(())
    }
}

impl McpServerSpec {
    pub fn display_name(&self) -> &str {
        self.name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.id)
    }

    pub fn check(&self) -> Result<()> {
        check_mcp_id(&self.id)?;
        if let Some(name) = &self.name
            && (name.is_empty() || name.chars().count() > MAX_NAME_CHARS)
        {
            return Err(invalid("mcp.name is empty or too long"));
        }
        http::trusted_url(self.url.as_str())?;
        if let Some(client_id) = &self.client_id
            && (client_id.is_empty()
                || client_id.chars().count() > MAX_CLIENT_ID_CHARS
                || client_id.chars().any(char::is_control))
        {
            return Err(invalid("mcp.clientId is invalid"));
        }
        if self.scopes.len() > MAX_SCOPES
            || self.scopes.iter().any(|scope| {
                scope.is_empty() || scope.chars().any(|c| c.is_whitespace() || c.is_control())
            })
        {
            return Err(invalid("mcp.scopes is invalid"));
        }
        let is_tool = |name: &String| {
            !name.is_empty()
                && name.len() <= MAX_TOOL_NAME_CHARS
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.:/".contains(c))
        };
        if self.unreviewed.len() > MAX_ENTRIES || !self.unreviewed.iter().all(is_tool) {
            return Err(invalid("mcp.unreviewed has a bad tool name"));
        }
        Ok(())
    }
}

/// Validates an MCP server identifier. It must be safe in paths, TOML keys and tool names, and
/// cannot collide with the app's own gateway server.
pub fn check_mcp_id(id: &str) -> Result<()> {
    if !is_plain(id) || id.eq_ignore_ascii_case(APP_SERVER) {
        return Err(invalid(format!("mcp server id can't be {id}")));
    }
    Ok(())
}

impl Cli {
    fn check(&self, url: &Url) -> Result<()> {
        if self.npm_version().is_none() {
            let address = http::trusted_url(&self.package)
                .map_err(|_| invalid("cli.package needs an exact version"))?;
            if address.origin() != url.origin() || !address.path().ends_with(".tgz") {
                return Err(invalid("cli.package is a .tgz on the origin of the file"));
            }
        }
        let command = &self.command;
        let is_taken = KNOWN_PROGRAMS.contains(&command.as_str())
            || SYSTEM_FOLDERS
                .iter()
                .any(|folder| std::path::Path::new(folder).join(command).exists());
        if !is_plain(command) || is_taken {
            return Err(invalid(format!("cli.command can't be {command}")));
        }
        for name in self.env.keys().chain(&self.login_code) {
            if !self.is_own_variable(name) {
                return Err(invalid(format!("{name} has to start like {command}")));
            }
        }
        let has_control = |text: &String| text.chars().any(char::is_control);
        let commands = [&self.login, &self.status];
        let commands = commands.into_iter().chain(&self.logout);
        if commands.flatten().chain(self.env.values()).any(has_control) {
            return Err(invalid("cli has control characters"));
        }
        // The assistants' programs get each word in a rule of their own.
        let is_word = |word: &String| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.:/=".contains(c))
        };
        let is_rule = |rule: &Vec<String>| !rule.is_empty() && rule.iter().all(is_word);
        if self.unreviewed.len() > MAX_ENTRIES || !self.unreviewed.iter().all(is_rule) {
            return Err(invalid("cli.unreviewed has a bad command"));
        }
        Ok(())
    }

    /// The version of a package of npm. `None` for an address.
    pub fn npm_version(&self) -> Option<&str> {
        let (name, version) = self.package.rsplit_once('@')?;
        let is_part = |part: &str| is_plain(part) && !part.starts_with('.');
        let is_name = match name.strip_prefix('@') {
            Some(scoped) => scoped
                .split_once('/')
                .is_some_and(|(scope, name)| is_part(scope) && is_part(name)),
            None => is_part(name),
        };
        let numbers = version.split(['-', '+']).next().unwrap_or_default();
        let is_exact = numbers.split('.').count() == 3
            && numbers
                .split('.')
                .all(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
            && version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-+.".contains(&b));
        (is_name && is_exact).then_some(version)
    }

    /// Whether a variable can only mean something to this program: `EXAMPLE_HOME` for `example`.
    /// Any other could change what the rest of the terminal does.
    fn is_own_variable(&self, name: &str) -> bool {
        let letters = |text: &str| {
            text.chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_uppercase())
                .collect::<String>()
        };
        name.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            && letters(name).starts_with(&letters(&self.command))
            && name.contains('_')
    }
}

/// Letters, digits, `-`, `_` and `.`, to use it in a path.
pub fn is_plain(text: &str) -> bool {
    text.len() <= MAX_NAME_CHARS
        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// A name as one line, without what could hide a part of it.
pub fn one_line(text: &str) -> String {
    let is_hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let words: String = text
        .chars()
        .map(|c| if is_hidden(c) { ' ' } else { c })
        .collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}
