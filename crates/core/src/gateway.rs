//! The local MCP server with the app's own tools: showing something beside the chat, using the
//! browser there and proposing feedback. Each run of an assistant has its own access, for its chat
//! only.

use std::collections::HashSet;
use std::path::Path as FilePath;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore as _;
use serde_json::{Value, json};
use subtle::ConstantTimeEq as _;
use tokio::net::TcpListener;

use crate::app_tools::{self, AppTool};
use crate::browser_tools;
use crate::core::Core;
use crate::error::{AppError, Result};
use crate::feedback;
use crate::model::{ActivityStatus, ChatItem, ItemContent};

/// The MCP name of the server.
pub const APP_SERVER: &str = "dupla";
const PROTOCOL_VERSION: &str = "2025-11-25";
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug)]
pub struct Gateway {
    core: Arc<Core>,
    port: u16,
    sessions: Mutex<Vec<Arc<Session>>>,
    /// `(chat, tool)` the person allowed for the rest of the chat.
    allowed: Mutex<HashSet<(String, String)>>,
}

/// One run of an assistant in a chat.
#[derive(Debug)]
struct Session {
    token: String,
    chat_id: String,
    workspace_id: String,
}

/// Access to the tools for one run of an assistant. It ends when this is dropped.
#[derive(Debug)]
pub struct Access {
    gateway: Arc<Gateway>,
    pub token: String,
    pub url: String,
    /// Tools that run without the assistant's review.
    pub unreviewed: Vec<String>,
}

impl Drop for Access {
    fn drop(&mut self) {
        lock(&self.gateway.sessions).retain(|session| session.token != self.token);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn random_token() -> String {
    let mut bytes = [0_u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

impl Gateway {
    pub async fn start(core: Arc<Core>) -> Result<Arc<Self>> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let gateway = Arc::new(Self {
            core,
            port: listener.local_addr()?.port(),
            sessions: Mutex::default(),
            allowed: Mutex::default(),
        });
        let router = Router::new()
            .route("/mcp", axum::routing::any(handle))
            .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
            .with_state(Arc::clone(&gateway));
        tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                tracing::error!(%error, "The gateway stopped");
            }
        });
        Ok(gateway)
    }

    /// Opens access for a run of an assistant in `chat_id`.
    pub fn open(self: &Arc<Self>, chat_id: &str, workspace_id: &str) -> Access {
        let token = random_token();
        let mut unreviewed = app_tools::unreviewed();
        let allowed = lock(&self.allowed);
        let allowed = allowed.iter().filter(|(chat, _)| chat == chat_id);
        unreviewed.extend(allowed.map(|(_, tool)| tool.clone()));
        lock(&self.sessions).push(Arc::new(Session {
            token: token.clone(),
            chat_id: chat_id.to_string(),
            workspace_id: workspace_id.to_string(),
        }));
        Access {
            gateway: Arc::clone(self),
            token,
            url: format!("http://127.0.0.1:{}/mcp", self.port),
            unreviewed,
        }
    }

    /// The person allowed a tool for the rest of a chat: from its next message, no review.
    pub fn allow(&self, chat_id: &str, tool: &str) {
        lock(&self.allowed).insert((chat_id.to_string(), tool.to_string()));
    }

    /// Forgets what was allowed in a chat.
    pub fn forget_chat(&self, chat_id: &str) {
        lock(&self.allowed).retain(|(chat, _)| chat != chat_id);
    }

    fn session(&self, headers: &HeaderMap) -> Option<Arc<Session>> {
        let token = headers
            .get(header::AUTHORIZATION)?
            .to_str()
            .ok()?
            .strip_prefix("Bearer ")?;
        lock(&self.sessions)
            .iter()
            .find(|session| session.token.as_bytes().ct_eq(token.as_bytes()).into())
            .cloned()
    }
}

async fn handle(
    State(gateway): State<Arc<Gateway>>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // Only assistants call the gateway: a page in a browser always sends its origin.
    let Some(session) = gateway
        .session(&headers)
        .filter(|_| !headers.contains_key(header::ORIGIN))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if method != Method::POST {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    match serde_json::from_slice::<Value>(&body) {
        Ok(message) if message["method"].is_string() => answer(&gateway, &session, &message).await,
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

async fn answer(gateway: &Gateway, session: &Session, message: &Value) -> Response {
    let id = &message["id"];
    if id.is_null() {
        return StatusCode::ACCEPTED.into_response();
    }
    match message["method"].as_str() {
        Some("initialize") => rpc_result(
            id,
            &json!({
                "protocolVersion": message["params"]["protocolVersion"]
                    .as_str()
                    .filter(|version| *version <= PROTOCOL_VERSION)
                    .unwrap_or(PROTOCOL_VERSION),
                "capabilities": {"tools": {}},
                "serverInfo": {
                    "name": crate::identity::APP_ID,
                    "title": crate::identity::APP_NAME,
                    "version": crate::identity::APP_VERSION,
                },
            }),
        ),
        Some("ping") => rpc_result(id, &json!({})),
        Some("tools/list") => rpc_result(id, &app_tools::list()),
        Some("tools/call") => {
            let params = &message["params"];
            let name = params["name"].as_str().unwrap_or_default();
            let arguments = &params["arguments"];
            let result = match AppTool::read(name, arguments) {
                Ok(tool) => run_app_tool(gateway, session, name, arguments, tool).await,
                Err(reason) => Err(reason),
            };
            match result {
                Ok(content) => rpc_result(id, &json!({"content": content})),
                Err(reason) => tool_error(id, &reason),
            }
        }
        _ => rpc_error(id, -32601, "This method is not available"),
    }
}

fn app_failed(error: AppError) -> String {
    tracing::error!(%error, "A tool of the app failed");
    "The app could not do it".to_string()
}

fn text(text: impl Into<String>) -> Value {
    json!({"type": "text", "text": text.into()})
}

/// Runs a tool of the app. Answers the content for the assistant, or why it failed.
async fn run_app_tool(
    gateway: &Gateway,
    session: &Session,
    name: &str,
    arguments: &Value,
    tool: AppTool,
) -> Result<Vec<Value>, String> {
    let core = &gateway.core;
    let workspace = core
        .store
        .workspace(&session.workspace_id)
        .map_err(app_failed)?;
    let folder = FilePath::new(&workspace.folder);
    let request = match tool {
        AppTool::View(request) => {
            let view = request.view(folder)?;
            core.add_item(&session.chat_id, ItemContent::View { view })
                .map_err(app_failed)?;
            return Ok(vec![text("Shown")]);
        }
        AppTool::Feedback(input) => {
            feedback::propose(core, &session.chat_id, &workspace, input).await?;
            return Ok(vec![text(feedback::SHOWN)]);
        }
        AppTool::Browser(request) => request,
    };
    let content = |status, output| ItemContent::Activity {
        activity: app_tools::activity(name, arguments),
        status,
        output,
    };
    let item = core
        .add_item(&session.chat_id, content(ActivityStatus::Running, None))
        .map_err(app_failed)?;
    let browser = core.host.browser();
    let result = browser_tools::run(&*browser, &session.chat_id, folder, request).await;
    let (status, output) = match &result {
        Ok(_) => (ActivityStatus::Completed, None),
        Err(reason) => (ActivityStatus::Failed, Some(reason.clone())),
    };
    core.save_item(&ChatItem {
        content: content(status, output),
        ..item
    })
    .map_err(app_failed)?;
    result
}

fn rpc_result(id: &Value, result: &Value) -> Response {
    axum::Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

fn rpc_error(id: &Value, code: i32, text: &str) -> Response {
    if id.is_null() {
        return StatusCode::ACCEPTED.into_response();
    }
    axum::Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}}))
        .into_response()
}

/// An error the assistant reads and can react to.
fn tool_error(id: &Value, text: &str) -> Response {
    rpc_result(
        id,
        &json!({"content": [{"type": "text", "text": text}], "isError": true}),
    )
}
