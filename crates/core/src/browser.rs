//! The browser beside the chat, as the core sees it. The window has the real one.

use std::pin::Pin;

use serde_json::Value;
use url::Url;

use crate::model::{BrowserTab, Viewport};

/// Keeps the end of what a page logs and requests. It runs in every page, before its own code.
pub const PAGE_LOG: &str = include_str!("../page/log.js");
/// Reads and empties nothing: answers what [`PAGE_LOG`] kept.
pub const READ_PAGE_LOG: &str = "window.__duplaLog ?? {console: [], network: []}";

const PLACE: &str = include_str!("../page/place.js");
const PLAYWRIGHT: &str = include_str!("../page/playwright-injected.js");
const AUTOMATION: &str = include_str!("../page/automation.js");

/// The script that defines `__dupla.run`, for a world apart from the page's own.
pub fn page_library() -> String {
    format!(
        "(() => {{ const module = {{}};\n{PLAYWRIGHT}\nconst playwright = new \
         (module.exports.InjectedScript())(globalThis, {{isUnderTest: false, sdkLanguage: \
         'javascript', testIdAttributeName: 'data-testid', stableRafCount: 1, browserName: \
         'webkit', shouldPrependErrorPrefix: false, isUtilityWorld: true, customEngines: []}});\n\
         {AUTOMATION}\nautomate(playwright) }})()"
    )
}

/// The body of a function that answers, as JSON, what there is in this point of a page: a
/// [`PagePlace`](crate::model::PagePlace) without where it is.
pub fn read_place(x: f64, y: f64) -> String {
    format!("{PLACE}\nreturn readPlace({{x: {x}, y: {y}}})")
}

/// How the browser opens the admin of a project the first time after a link with its code.
#[derive(Debug)]
pub struct AdminSignIn {
    /// The page of the platform that signs the person in and goes on to the admin.
    pub page: Url,
    /// Gives that page the code. It never is in its address: it would stay in the history, and
    /// the page would have to accept the ones of any link in any browser.
    pub script: String,
}

/// What a page or the window answers, or why not, in words for the assistant.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    System,
    Light,
    Dark,
}

/// The pages open beside each chat. The person and the assistant share them.
pub trait Browser: Send + Sync {
    /// The tabs of a chat, in order.
    fn tabs(&self, chat_id: &str) -> Vec<BrowserTab>;

    /// The tab of a chat that was used last.
    fn current(&self, chat_id: &str) -> Option<BrowserTab>;

    /// Looks at what a tab is doing now. The rest answers what was seen last.
    fn refresh<'a>(&'a self, tab_id: &'a str) -> Answer<'a, ()>;

    /// How many pages a tab has shown. A script never ends if its page goes away.
    fn pages_shown(&self, tab_id: &str) -> u64;

    /// Opens a tab. `show` brings it to the person.
    fn open<'a>(&'a self, chat_id: &'a str, url: Option<Url>, show: bool)
    -> Answer<'a, BrowserTab>;

    /// Makes a tab the current one and brings it to the person.
    fn show(&self, tab_id: &str);

    /// Starts to load a page. The tab is loading until it ends.
    fn navigate<'a>(&'a self, tab_id: &'a str, url: Url) -> Answer<'a, ()>;

    /// Loads the page of a tab again.
    fn reload(&self, tab_id: &str);

    fn close<'a>(&'a self, tab_id: &'a str) -> Answer<'a, ()>;

    /// Calls a function of [`page_library`] in the page.
    fn run<'a>(&'a self, tab_id: &'a str, function: &'a str, input: Value) -> Answer<'a, Value>;

    /// Runs the body of an async function in the page's own world.
    fn evaluate<'a>(&'a self, tab_id: &'a str, body: &'a str) -> Answer<'a, Value>;

    /// Puts a real pointer over a point of the page: styles for it don't notice a made up event.
    fn hover<'a>(&'a self, tab_id: &'a str, x: f64, y: f64) -> Answer<'a, ()>;

    /// What the page shows, as PNG, at most `max_width` pixels wide.
    fn screenshot<'a>(&'a self, tab_id: &'a str, max_width: u32) -> Answer<'a, Vec<u8>>;

    fn set_viewport<'a>(&'a self, tab_id: &'a str, viewport: Viewport) -> Answer<'a, ()>;

    fn set_color_scheme<'a>(&'a self, tab_id: &'a str, scheme: ColorScheme) -> Answer<'a, ()>;

    /// Answers the dialog a page is waiting on.
    fn answer_dialog<'a>(
        &'a self,
        tab_id: &'a str,
        accept: bool,
        text: Option<String>,
    ) -> Answer<'a, ()>;

    fn start_recording<'a>(&'a self, tab_id: &'a str) -> Answer<'a, ()>;

    /// Ends the recording and answers the video, as MP4.
    fn stop_recording<'a>(&'a self, tab_id: &'a str) -> Answer<'a, Vec<u8>>;
}
