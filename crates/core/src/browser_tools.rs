//! The `preview_*` tools, as in T3 Code: the assistant uses the browser the person sees beside
//! the chat. What each one does to a page is in `page/automation.js`.

use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::browser::{Browser, ColorScheme, READ_PAGE_LOG};
use crate::files;
use crate::http;
use crate::model::{BrowserTab, Viewport};

const DEFAULT_TIMEOUT_MS: u64 = 15_000;
const MAX_TIMEOUT_MS: u64 = 60_000;
const POLL: Duration = Duration::from_millis(60);
/// What a click started shows up a moment later.
const SETTLE: Duration = Duration::from_millis(250);
const MAX_SCREENSHOT_WIDTH: u32 = 1280;
const MAX_VALUE_BYTES: usize = 64 * 1024;
const MAX_UPLOAD_BYTES: u64 = 20 * 1024 * 1024;
const NO_TAB: &str = "No active preview tab was found. Call preview_open first.";
const CLOSED: &str = "This browser tab is closed. Call preview_open.";
const PAGE_CHANGED: &str =
    "The page changed before answering. Take a fresh snapshot before trying again.";
/// For what doesn't have a limit of its own.
const ANSWER_LIMIT: Duration = Duration::from_secs(70);
const DIALOG_PENDING: &str =
    "A browser dialog is pending. Read preview_status and resolve it with preview_dialog.";

/// A call to one of the tools, checked.
#[derive(Debug)]
pub enum BrowserRequest {
    Status(TabInput),
    Open(OpenInput),
    Navigate(NavigateInput),
    Close(TabInput),
    Resize(TabInput, Viewport),
    SetAppearance(TabInput, ColorScheme),
    Snapshot(SnapshotInput),
    Act(ActInput),
    Evaluate(EvaluateInput),
    WaitFor(WaitInput),
    Dialog(DialogInput),
    StartRecording(TabInput),
    StopRecording(TabInput),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabInput {
    tab_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenInput {
    #[serde(flatten)]
    tab: TabInput,
    url: Option<String>,
    #[serde(default = "yes")]
    open: bool,
    #[serde(default = "yes")]
    reuse_existing_tab: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigateInput {
    #[serde(flatten)]
    tab: TabInput,
    url: String,
    #[serde(default)]
    readiness: Readiness,
    timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Readiness {
    #[default]
    Load,
    None,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
enum ResizeInput {
    Fill,
    Freeform {
        width: u32,
        height: u32,
    },
    Preset {
        preset: Preset,
        #[serde(default)]
        orientation: Option<Orientation>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Preset {
    Phone,
    LargePhone,
    Tablet,
    Laptop,
    Desktop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Orientation {
    Portrait,
    Landscape,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppearanceInput {
    color_scheme: SchemeInput,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum SchemeInput {
    System,
    Light,
    Dark,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInput {
    #[serde(flatten)]
    tab: TabInput,
    #[serde(default)]
    include_image: bool,
    #[serde(default)]
    save: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActInput {
    #[serde(flatten)]
    tab: TabInput,
    action: Action,
    timeout_ms: Option<u64>,
    #[serde(default)]
    paths: Vec<String>,
    /// What the action needs, as `page/automation.js` reads it.
    #[serde(flatten)]
    rest: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Click,
    Type,
    Hover,
    Select,
    Drag,
    Upload,
    Press,
    Scroll,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluateInput {
    #[serde(flatten)]
    tab: TabInput,
    expression: String,
    #[serde(default = "yes")]
    await_promise: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitInput {
    #[serde(flatten)]
    tab: TabInput,
    timeout_ms: Option<u64>,
    #[serde(flatten)]
    conditions: serde_json::Map<String, Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogInput {
    #[serde(flatten)]
    tab: TabInput,
    accept: bool,
    prompt_text: Option<String>,
}

fn yes() -> bool {
    true
}

impl BrowserRequest {
    /// The request of a call. `None` when the tool is another one.
    pub fn read(tool: &str, arguments: &Value) -> Option<Result<Self, String>> {
        // Some assistants send nothing when no argument is needed.
        let arguments = if arguments.is_null() {
            json!({})
        } else {
            arguments.clone()
        };
        fn read<T: serde::de::DeserializeOwned>(arguments: Value) -> Result<T, String> {
            serde_json::from_value(arguments).map_err(|error| format!("Invalid arguments: {error}"))
        }
        Some(match tool {
            "preview_status" => read(arguments).map(Self::Status),
            "preview_open" => read(arguments).map(Self::Open),
            "preview_navigate" => read(arguments).map(Self::Navigate),
            "preview_close" => read(arguments).map(Self::Close),
            "preview_resize" => read(arguments.clone()).and_then(|tab| {
                let viewport: ResizeInput = read(arguments)?;
                Ok(Self::Resize(tab, viewport.viewport()))
            }),
            "preview_set_appearance" => read(arguments.clone()).and_then(|tab| {
                let AppearanceInput { color_scheme } = read(arguments)?;
                let scheme = match color_scheme {
                    SchemeInput::System => ColorScheme::System,
                    SchemeInput::Light => ColorScheme::Light,
                    SchemeInput::Dark => ColorScheme::Dark,
                };
                Ok(Self::SetAppearance(tab, scheme))
            }),
            "preview_snapshot" => read(arguments).map(Self::Snapshot),
            "preview_act" => read(arguments).and_then(|act: ActInput| {
                act.check()?;
                Ok(Self::Act(act))
            }),
            "preview_evaluate" => read(arguments).map(Self::Evaluate),
            "preview_wait_for" => read(arguments).map(Self::WaitFor),
            "preview_dialog" => read(arguments).map(Self::Dialog),
            "preview_recording_start" => read(arguments).map(Self::StartRecording),
            "preview_recording_stop" => read(arguments).map(Self::StopRecording),
            _ => return None,
        })
    }
}

impl ResizeInput {
    fn viewport(self) -> Viewport {
        let (preset, orientation) = match self {
            Self::Fill => return Viewport::Fill,
            Self::Freeform { width, height } => {
                let side = |side: u32| side.clamp(240, 3840);
                return Viewport::Fixed {
                    width: side(width),
                    height: side(height),
                };
            }
            Self::Preset {
                preset,
                orientation,
            } => (preset, orientation),
        };
        let (width, height) = match preset {
            Preset::Phone => (393, 852),
            Preset::LargePhone => (430, 932),
            Preset::Tablet => (820, 1180),
            Preset::Laptop => (1280, 800),
            Preset::Desktop => (1920, 1080),
        };
        let is_turned = match orientation {
            Some(Orientation::Portrait) => width > height,
            Some(Orientation::Landscape) => height > width,
            None => false,
        };
        if is_turned {
            Viewport::Fixed {
                width: height,
                height: width,
            }
        } else {
            Viewport::Fixed { width, height }
        }
    }
}

impl ActInput {
    /// What the schema can't say: the fields each action needs.
    fn check(&self) -> Result<(), String> {
        let has = |name: &str| self.rest.get(name).is_some_and(|value| !value.is_null());
        let is_named = has("locator") || has("selector");
        if has("locator") && has("selector") {
            return Err("Provide at most one of selector or locator.".to_string());
        }
        if has("x") != has("y") {
            return Err("Coordinates require both x and y.".to_string());
        }
        let problem = match self.action {
            Action::Click | Action::Hover if is_named == has("x") => "Provide exactly one target.",
            Action::Type if !has("text") => "type needs text.",
            Action::Select if !is_named || !has("values") => {
                "select needs values, and exactly one of selector or locator."
            }
            Action::Drag if !has("source") || !has("target") => "drag needs source and target.",
            Action::Upload if self.paths.is_empty() => "upload needs paths.",
            Action::Press if !has("key") => "press needs a key.",
            Action::Scroll if !has("deltaX") && !has("deltaY") => "Provide deltaX or deltaY.",
            _ => return Ok(()),
        };
        Err(problem.to_string())
    }
}

/// An address as people write it: without `https://` is fine.
pub fn web_address(text: &str) -> Result<Url, String> {
    let text = text.trim();
    let full = if text.contains("://") {
        text.to_string()
    } else if text.starts_with("localhost") || text.starts_with("127.0.0.1") {
        format!("http://{text}")
    } else {
        format!("https://{text}")
    };
    http::trusted_url(&full)
        .map_err(|_| "Use a public https address, such as https://example.com.".to_string())
}

fn deadline(timeout_ms: Option<u64>) -> Instant {
    let timeout = timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS).min(MAX_TIMEOUT_MS);
    Instant::now() + Duration::from_millis(timeout)
}

fn structured(value: &Value) -> Vec<Value> {
    vec![json!({"type": "text", "text": value.to_string()})]
}

/// Runs a request in the browser of a chat. Answers the content for the assistant.
pub async fn run(
    browser: &dyn Browser,
    chat_id: &str,
    folder: &Path,
    request: BrowserRequest,
) -> Result<Vec<Value>, String> {
    let page = Page { browser, chat_id };
    match request {
        BrowserRequest::Status(input) => {
            let tab = match &input.tab_id {
                Some(_) => Some(page.tab(&input)?),
                None => browser.current(chat_id),
            };
            Ok(structured(&page.status(tab)))
        }
        BrowserRequest::Open(input) => page.open(input).await,
        BrowserRequest::Navigate(input) => {
            let tab = page.tab(&input.tab)?;
            browser.navigate(&tab.id, web_address(&input.url)?).await?;
            if input.readiness == Readiness::Load {
                page.loaded(&tab.id, deadline(input.timeout_ms)).await?;
            }
            Ok(structured(&page.status(page.find(&tab.id))))
        }
        BrowserRequest::Close(input) => {
            let tab = page.tab(&input)?;
            browser.close(&tab.id).await?;
            Ok(structured(&page.status(browser.current(chat_id))))
        }
        BrowserRequest::Resize(input, viewport) => {
            let tab = page.tab(&input)?;
            browser.set_viewport(&tab.id, viewport).await?;
            tokio::time::sleep(SETTLE).await;
            let size = browser.run(&tab.id, "pageSize", json!({})).await?;
            Ok(structured(
                &json!({"tabId": tab.id, "setting": viewport, "viewport": size}),
            ))
        }
        BrowserRequest::SetAppearance(input, scheme) => {
            let tab = page.tab(&input)?;
            browser.set_color_scheme(&tab.id, scheme).await?;
            Ok(structured(&json!({"tabId": tab.id})))
        }
        BrowserRequest::Snapshot(input) => page.snapshot(folder, input).await,
        BrowserRequest::Act(input) => page.act(folder, input).await,
        BrowserRequest::Evaluate(input) => page.evaluate(input).await,
        BrowserRequest::WaitFor(input) => {
            let tab = page.tab(&input.tab)?;
            page.wait_for(&tab.id, input).await
        }
        BrowserRequest::Dialog(input) => {
            let tab = page.tab(&input.tab)?;
            if tab.dialog.is_none() {
                return Err("No dialog is open on this tab.".to_string());
            }
            browser
                .answer_dialog(&tab.id, input.accept, input.prompt_text)
                .await?;
            tokio::time::sleep(SETTLE).await;
            Ok(structured(&page.status(page.find(&tab.id))))
        }
        BrowserRequest::StartRecording(input) => {
            let tab = page.tab(&input)?;
            if tab.is_recording {
                return Err("This tab is already being recorded.".to_string());
            }
            browser.start_recording(&tab.id).await?;
            Ok(structured(&json!({"tabId": tab.id, "recording": true})))
        }
        BrowserRequest::StopRecording(input) => {
            let tab = page.tab(&input)?;
            let video = browser.stop_recording(&tab.id).await?;
            let path = save(folder, "recording", "mp4", &video)?;
            Ok(structured(&json!({"tabId": tab.id, "path": path})))
        }
    }
}

/// Writes a file of the browser in the results of the workspace. Answers its path there.
fn save(folder: &Path, name: &str, extension: &str, bytes: &[u8]) -> Result<String, String> {
    files::save_result(folder, &format!("{name}.{extension}"), bytes).map_err(|error| {
        tracing::warn!(%error, "Could not save a file of the browser");
        "The file could not be saved in the working folder.".to_string()
    })
}

/// The tabs of a chat, for one request.
struct Page<'a> {
    browser: &'a dyn Browser,
    chat_id: &'a str,
}

impl Page<'_> {
    fn find(&self, tab_id: &str) -> Option<BrowserTab> {
        let tabs = self.browser.tabs(self.chat_id);
        tabs.into_iter().find(|tab| tab.id == tab_id)
    }

    /// The tab a request names, or the current one.
    fn tab(&self, input: &TabInput) -> Result<BrowserTab, String> {
        match &input.tab_id {
            Some(id) => self.find(id).ok_or_else(|| {
                format!("Preview tab {id} was not found. Omit tabId to use the current tab, or call preview_open.")
            }),
            None => self
                .browser
                .current(self.chat_id)
                .ok_or_else(|| NO_TAB.to_string()),
        }
    }

    fn status(&self, tab: Option<BrowserTab>) -> Value {
        let tabs: Vec<Value> = self
            .browser
            .tabs(self.chat_id)
            .iter()
            .map(|tab| json!({"tabId": tab.id, "url": tab.url, "title": tab.title}))
            .collect();
        let Some(tab) = tab else {
            return json!({"tabId": null, "tabs": tabs});
        };
        let mut status = json!({
            "tabId": tab.id,
            "url": tab.url,
            "title": tab.title,
            "loading": tab.is_loading,
            "viewport": tab.viewport,
            "tabs": tabs,
        });
        if let Some(error) = tab.load_error {
            status["loadError"] = json!(error);
        }
        if let Some(dialog) = tab.dialog {
            status["dialog"] = json!({
                "type": dialog.kind,
                "message": dialog.message,
                "defaultValue": dialog.default_text,
            });
        }
        status
    }

    async fn open(&self, input: OpenInput) -> Result<Vec<Value>, String> {
        if input.tab.tab_id.is_some() && !input.reuse_existing_tab {
            return Err("tabId cannot be combined with reuseExistingTab=false.".to_string());
        }
        let url = input.url.as_deref().map(web_address).transpose()?;
        let known = match &input.tab.tab_id {
            Some(_) => Some(self.tab(&input.tab)?),
            None if input.reuse_existing_tab => self.browser.current(self.chat_id),
            None => None,
        };
        let has_page = url.is_some();
        let tab = match known {
            Some(tab) => {
                if let Some(url) = url {
                    self.browser.navigate(&tab.id, url).await?;
                }
                if input.open {
                    self.browser.show(&tab.id);
                }
                tab
            }
            None => self.browser.open(self.chat_id, url, input.open).await?,
        };
        if has_page {
            self.loaded(&tab.id, deadline(None)).await?;
        }
        Ok(structured(&self.status(self.find(&tab.id))))
    }

    /// Waits until a page ends loading, or needs an answer. One that takes too long goes on.
    async fn loaded(&self, tab_id: &str, deadline: Instant) -> Result<(), String> {
        loop {
            self.browser.refresh(tab_id).await?;
            let tab = self.find(tab_id).ok_or(CLOSED)?;
            if !tab.is_loading || tab.dialog.is_some() || Instant::now() >= deadline {
                return Ok(());
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// Waits for something that runs in a page, unless the page can't answer anymore.
    async fn answered<T>(
        &self,
        tab_id: &str,
        answer: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let page = self.browser.pages_shown(tab_id);
        let stopped = async {
            loop {
                tokio::time::sleep(POLL).await;
                match self.find(tab_id) {
                    Some(tab) if tab.dialog.is_some() => return DIALOG_PENDING,
                    Some(_) if self.browser.pages_shown(tab_id) != page => return PAGE_CHANGED,
                    Some(_) => {}
                    None => return CLOSED,
                }
            }
        };
        tokio::select! {
            // What the page did answer comes first.
            biased;
            result = answer => result,
            reason = stopped => Err(reason.to_string()),
            () = tokio::time::sleep(ANSWER_LIMIT) => Err("The page did not answer.".to_string()),
        }
    }

    async fn call(&self, tab_id: &str, function: &str, input: Value) -> Result<Value, String> {
        let answer = self
            .answered(tab_id, self.browser.run(tab_id, function, input))
            .await?;
        match answer["error"].as_str() {
            Some(error) => Err(error.to_string()),
            None => Ok(answer),
        }
    }

    async fn snapshot(&self, folder: &Path, input: SnapshotInput) -> Result<Vec<Value>, String> {
        let tab = self.tab(&input.tab)?;
        let mut snapshot = self.call(&tab.id, "snapshot", json!({})).await?;
        let log = self
            .answered(
                &tab.id,
                self.browser
                    .evaluate(&tab.id, &format!("return {READ_PAGE_LOG}")),
            )
            .await
            .unwrap_or_default();
        snapshot["tabId"] = json!(tab.id);
        snapshot["consoleEntries"] = log["console"].clone();
        snapshot["networkEntries"] = log["network"].clone();
        if let Some(error) = tab.load_error {
            snapshot["loadError"] = json!(error);
        }
        if !input.include_image && !input.save {
            return Ok(structured(&snapshot));
        }
        let image = self.browser.screenshot(&tab.id, MAX_SCREENSHOT_WIDTH);
        let image = self.answered(&tab.id, image).await?;
        if input.save {
            snapshot["screenshotPath"] = json!(save(folder, "screenshot", "png", &image)?);
        }
        let mut content = structured(&snapshot);
        if input.include_image {
            content.push(json!({
                "type": "image",
                "mimeType": "image/png",
                "data": STANDARD.encode(&image),
            }));
        }
        Ok(content)
    }

    async fn act(&self, folder: &Path, input: ActInput) -> Result<Vec<Value>, String> {
        let tab = self.tab(&input.tab)?;
        if tab.dialog.is_some() {
            return Err(DIALOG_PENDING.to_string());
        }
        let limit = deadline(input.timeout_ms);
        let mut call = Value::Object(input.rest);
        call["action"] = json!(input.action);
        call["timeoutMs"] = json!(
            input
                .timeout_ms
                .unwrap_or(DEFAULT_TIMEOUT_MS)
                .min(MAX_TIMEOUT_MS)
        );
        if input.action == Action::Upload {
            call["files"] = input
                .paths
                .iter()
                .map(|path| file_payload(folder, path))
                .collect::<Result<Vec<_>, _>>()?
                .into();
        }
        let mut answer = self.call(&tab.id, "act", call).await?;
        if input.action == Action::Hover
            && let (Some(x), Some(y)) =
                (answer["point"]["x"].as_f64(), answer["point"]["y"].as_f64())
        {
            self.browser.hover(&tab.id, x, y).await?;
            answer = json!({});
        }
        // What it started, such as another page or a dialog, shows up now.
        tokio::time::sleep(SETTLE).await;
        self.loaded(&tab.id, limit).await?;
        if let Some(tab) = self.find(&tab.id) {
            answer["url"] = json!(tab.url);
            answer["title"] = json!(tab.title);
            if tab.dialog.is_some() {
                answer["dialog"] = self.status(Some(tab))["dialog"].clone();
            }
        }
        // A page can open another one, in a tab of its own.
        if let Some(current) = self.browser.current(self.chat_id)
            && current.id != tab.id
        {
            answer["openedTab"] = json!({"tabId": current.id, "url": current.url});
        }
        Ok(structured(&answer))
    }

    async fn evaluate(&self, input: EvaluateInput) -> Result<Vec<Value>, String> {
        let tab = self.tab(&input.tab)?;
        let expression = &input.expression;
        let value = if input.await_promise { "await " } else { "" };
        let body = format!("return {value}(\n{expression}\n)");
        let mut result = self
            .answered(&tab.id, self.browser.evaluate(&tab.id, &body))
            .await;
        // Statements aren't an expression: they are the body of a function.
        if matches!(&result, Err(error) if error.contains("SyntaxError")) {
            result = self
                .answered(&tab.id, self.browser.evaluate(&tab.id, expression))
                .await;
        }
        let value = result?;
        if value.to_string().len() > MAX_VALUE_BYTES {
            return Err(format!(
                "The result is larger than {MAX_VALUE_BYTES} bytes. Return less."
            ));
        }
        Ok(structured(&json!({"value": value})))
    }

    /// Each page has its own script, so a new page starts the wait again.
    async fn wait_for(&self, tab_id: &str, input: WaitInput) -> Result<Vec<Value>, String> {
        if input.conditions.is_empty() {
            return Err("Provide at least one wait condition.".to_string());
        }
        let limit = deadline(input.timeout_ms);
        loop {
            self.loaded(tab_id, limit).await?;
            let left = limit.saturating_duration_since(Instant::now()).as_millis();
            let mut call = Value::Object(input.conditions.clone());
            call["timeoutMs"] = json!(left);
            match self.call(tab_id, "waitFor", call).await {
                Ok(_) => return Ok(structured(&self.status(self.find(tab_id)))),
                Err(error) if Instant::now() >= limit || error == DIALOG_PENDING => {
                    return Err(error);
                }
                // The page changed while waiting.
                Err(_) => tokio::time::sleep(POLL).await,
            }
        }
    }
}

/// A file of the workspace, as a page receives it.
fn file_payload(folder: &Path, path: &str) -> Result<Value, String> {
    let missing = || format!("There is no file {path} in the working folder");
    let relative = files::relative_to(folder, path).ok_or_else(missing)?;
    let bytes = files::read(folder, &relative, MAX_UPLOAD_BYTES).map_err(|error| {
        tracing::warn!(%error, "Could not read a file for a page");
        missing()
    })?;
    let name = Path::new(&relative).file_name().unwrap_or_default();
    Ok(json!({
        "name": name.to_string_lossy(),
        "mimeType": mime_type(&relative),
        "buffer": STANDARD.encode(bytes),
    }))
}

fn mime_type(path: &str) -> &'static str {
    let extension = path.rsplit('.').next().unwrap_or_default();
    match extension.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "csv" => "text/csv",
        "txt" | "md" => "text/plain",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}
