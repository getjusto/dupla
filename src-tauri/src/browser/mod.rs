//! The browser beside the chat: a webview per tab, over the space the interface leaves for it.
//! The person and the assistant share the tabs of a chat. A page can't call the app, and each
//! workspace keeps its own sessions, so the sign-ins of a brand never reach another one.

pub mod commands;
mod downloads;
mod page;
pub mod popups;
mod recording;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use dupla_core::app::Dupla;
use dupla_core::browser::{Answer, Browser, ColorScheme, PAGE_LOG};
use dupla_core::model::{AppEvent, BrowserTab, PageDialog, PagePlace, Viewport};
use serde::Deserialize;
use serde_json::Value;
use tauri::webview::{NewWindowResponse, PageLoadEvent, PermissionResponse, WebviewBuilder};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager as _, Rect, Webview, WebviewUrl};
use tokio::sync::oneshot;
use url::Url;

use downloads::Download;

use crate::editing::{self, Edit};
use crate::right_click::{self, Press};
use crate::{MAIN, emit};

const BLANK: &str = "about:blank";
/// Before the id of a workspace: its chat doesn't exist until the first message.
const DRAFT: &str = "workspace:";
/// Safari's own: some sites refuse a browser they don't know.
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
    (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// Pages change address and title by themselves, without loading.
const WATCH_INTERVAL: Duration = Duration::from_millis(400);
/// How much bigger or smaller a page can look, as in Safari.
const ZOOMS: [f64; 11] = [0.5, 0.67, 0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0, 3.0];
/// Size of a page nobody has seen yet.
const UNSEEN_AREA: Bounds = Bounds {
    x: 0.0,
    y: 0.0,
    width: 1100.0,
    height: 760.0,
};

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZoomStep {
    In,
    Out,
    Reset,
}

/// In the interface's own pixels.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Bounds {
    /// Where a page of a size of its own goes in this space, and how much smaller it looks.
    fn fit(self, viewport: Viewport) -> (Self, f64) {
        let Viewport::Fixed { width, height } = viewport else {
            return (self, 1.0);
        };
        let (width, height) = (f64::from(width), f64::from(height));
        let scale = (self.width / width).min(self.height / height).min(1.0);
        let fitted = Self {
            x: self.x + (self.width - width * scale) / 2.0,
            y: self.y,
            width: width * scale,
            height: height * scale,
        };
        (fitted, scale)
    }
}

impl From<Bounds> for Rect {
    fn from(bounds: Bounds) -> Self {
        Self {
            position: LogicalPosition::new(bounds.x, bounds.y).into(),
            size: LogicalSize::new(bounds.width.max(1.0), bounds.height.max(1.0)).into(),
        }
    }
}

struct Tab {
    view: BrowserTab,
    webview: Webview,
    pages_shown: u64,
    /// A link of another page opened it.
    is_popup: bool,
}

#[derive(Default)]
struct State {
    /// In the order they were opened.
    tabs: Vec<Tab>,
    /// The tab used last in each chat.
    current: HashMap<String, String>,
    /// The tab on screen and the space it has.
    placed: Option<(String, Bounds)>,
    opened: u64,
    /// By the address of what they bring.
    downloads: HashMap<String, Download>,
}

#[derive(Clone)]
pub struct Tabs {
    app: AppHandle,
    state: Arc<Mutex<State>>,
}

fn failed(error: impl std::fmt::Display) -> String {
    tracing::warn!(%error, "The browser failed");
    format!("The browser failed: {error}")
}

fn fit(webview: &Webview, area: Bounds, view: &BrowserTab) -> Result<(), String> {
    let (bounds, scale) = area.fit(view.viewport);
    webview.set_bounds(bounds.into()).map_err(failed)?;
    webview.set_zoom(scale * view.zoom).map_err(failed)
}

const CLOSED: &str = "This browser tab is closed. Call preview_open.";

impl Tabs {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn webview(&self, tab_id: &str) -> Result<Webview, String> {
        let state = self.state();
        let tab = state.tabs.iter().find(|tab| tab.view.id == tab_id);
        tab.map(|tab| tab.webview.clone())
            .ok_or_else(|| CLOSED.to_string())
    }

    fn chat_of(&self, tab_id: &str) -> Option<String> {
        let state = self.state();
        let tab = state.tabs.iter().find(|tab| tab.view.id == tab_id)?;
        Some(tab.view.chat_id.clone())
    }

    fn workspace_of(&self, chat_id: &str) -> Result<String, String> {
        match chat_id.strip_prefix(DRAFT) {
            Some(workspace) => Ok(workspace.to_string()),
            None => self
                .app
                .state::<Arc<Dupla>>()
                .chat_workspace(chat_id)
                .map_err(failed),
        }
    }

    /// Whether a link opened this tab and no page arrived.
    fn is_empty_popup(&self, tab_id: &str) -> bool {
        let state = self.state();
        let tab = state.tabs.iter().find(|tab| tab.view.id == tab_id);
        tab.is_some_and(|tab| tab.is_popup && tab.pages_shown == 0)
    }

    /// Changes what is known of a tab and tells the interface, if something changed.
    fn update(&self, tab_id: &str, change: impl FnOnce(&mut BrowserTab)) {
        let chat_id = {
            let mut state = self.state();
            let Some(tab) = state.tabs.iter_mut().find(|tab| tab.view.id == tab_id) else {
                return;
            };
            let before = tab.view.clone();
            change(&mut tab.view);
            if tab.view == before {
                return;
            }
            before.chat_id
        };
        self.announce(&chat_id);
    }

    fn announce(&self, chat_id: &str) {
        emit(
            &self.app,
            AppEvent::BrowserTabs {
                chat_id: chat_id.to_string(),
                tabs: self.tabs(chat_id),
            },
        );
    }

    /// Opens what a link of a page wants in another tab.
    fn open_popup<'a>(&'a self, chat_id: &'a str, url: Url) -> Answer<'a, BrowserTab> {
        Box::pin(self.create(chat_id, Some(url), true, true))
    }

    /// Opens beside a tab what one of its links opens apart.
    fn open_link(&self, opener: &str, url: Url) {
        if Dupla::web_address(url.as_str()).is_err() {
            return;
        }
        let (tabs, opener) = (self.clone(), opener.to_string());
        tauri::async_runtime::spawn(async move {
            let Some(chat_id) = tabs.chat_of(&opener) else {
                return;
            };
            if let Err(error) = tabs.open_popup(&chat_id, url).await {
                tracing::warn!(%error, "Could not open the tab of a page");
            }
        });
    }

    async fn create(
        &self,
        chat_id: &str,
        url: Option<Url>,
        show: bool,
        is_popup: bool,
    ) -> Result<BrowserTab, String> {
        let window = self.app.get_window(MAIN).ok_or("There is no window")?;
        let workspace = self.workspace_of(chat_id)?;
        let id = {
            let mut state = self.state();
            state.opened += 1;
            format!("tab_{}", state.opened)
        };
        let dupla = self.app.state::<Arc<Dupla>>();
        let sign_in = url
            .as_ref()
            .and_then(|url| dupla.admin_sign_in(&workspace, url));
        let url = sign_in.as_ref().map(|to| to.page.clone()).or(url);
        let blank = Url::parse(BLANK).map_err(failed)?;
        let (popups, titles, loads) = (self.clone(), self.clone(), self.clone());
        let (popup_id, title_id, load_id) = (id.clone(), id.clone(), id.clone());
        let (downloads, download_id) = (self.clone(), id.clone());
        let builder = WebviewBuilder::new(&id, WebviewUrl::External(blank))
            .user_agent(USER_AGENT)
            .initialization_script(PAGE_LOG)
            .zoom_hotkeys_enabled(false)
            .focused(false)
            // A file can be let go on a page that takes them.
            .disable_drag_drop_handler()
            .on_navigation(|url| url.as_str() == BLANK || Dupla::web_address(url.as_str()).is_ok())
            .on_new_window(move |url, features| {
                if features.size().is_none() {
                    popups.open_link(&popup_id, url);
                    return NewWindowResponse::Deny;
                }
                let (tabs, opener) = (popups.clone(), popup_id.clone());
                let on_link = move |url| tabs.open_link(&opener, url);
                match popups::open(&popups.app, &url, features, on_link) {
                    Ok(window) => NewWindowResponse::Create { window },
                    Err(error) => {
                        tracing::warn!(%error, "Could not open the window of a page");
                        NewWindowResponse::Deny
                    }
                }
            })
            .on_document_title_changed(move |_, _| titles.watch(&title_id))
            .on_page_load(move |_, load| {
                if load.event() == PageLoadEvent::Started {
                    loads.page_started(&load_id);
                }
                loads.watch(&load_id);
            })
            // Pages can't use the camera or the microphone: nothing here needs them.
            .on_permission_request(|_, _| PermissionResponse::Deny)
            .on_download(move |_, event| downloads.download(&download_id, event));
        let builder = match sign_in {
            Some(to) => builder.initialization_script(to.script),
            None => builder,
        };
        let builder = match page::data_store(&workspace) {
            Some(store) => builder.profile_identifier(store),
            // Before macOS 14 there is one store for every page: better none.
            None => builder.incognito(true),
        };
        let area = self
            .state()
            .placed
            .as_ref()
            .map_or(UNSEEN_AREA, |placed| placed.1);
        let place = Rect::from(area);
        let webview = window
            .add_child(builder, place.position, place.size)
            .map_err(failed)?;
        webview.hide().map_err(failed)?;
        let (dialogs, failures) = (self.clone(), self.clone());
        let (dialog_id, failure_id) = (id.clone(), id.clone());
        page::listen(
            &webview,
            &id,
            move |dialog| dialogs.update(&dialog_id, |tab| tab.dialog = dialog),
            move |error| failures.update(&failure_id, |tab| tab.load_error = Some(error)),
        )?;
        let (menus, menu_id) = (self.clone(), id.clone());
        right_click::listen(&webview, move |press| menus.open_menu(&menu_id, press))
            .map_err(failed)?;
        let view = BrowserTab {
            id: id.clone(),
            chat_id: chat_id.to_string(),
            url: url.as_ref().map(Url::to_string),
            title: None,
            is_loading: url.is_some(),
            load_error: None,
            can_go_back: false,
            can_go_forward: false,
            viewport: Viewport::Fill,
            zoom: 1.0,
            dialog: None,
            is_recording: false,
        };
        {
            let mut state = self.state();
            state.tabs.push(Tab {
                view: view.clone(),
                webview,
                pages_shown: 0,
                is_popup,
            });
            state.current.insert(chat_id.to_string(), id.clone());
        }
        self.announce(chat_id);
        self.keep_watching(&id);
        if show {
            self.show(&id);
        }
        if let Some(url) = url {
            self.navigate(&id, url).await?;
        }
        Ok(view)
    }

    fn page_started(&self, tab_id: &str) {
        let mut state = self.state();
        if let Some(tab) = state.tabs.iter_mut().find(|tab| tab.view.id == tab_id) {
            tab.pages_shown += 1;
        }
        drop(state);
        self.update(tab_id, |tab| tab.load_error = None);
    }

    /// Looks at a tab from time to time while it is open.
    fn keep_watching(&self, tab_id: &str) {
        let (tabs, tab_id) = (self.clone(), tab_id.to_string());
        tauri::async_runtime::spawn(async move {
            while tabs.webview(&tab_id).is_ok() {
                tabs.watch(&tab_id);
                tokio::time::sleep(WATCH_INTERVAL).await;
            }
        });
    }

    /// Reads where a tab is, without waiting.
    fn watch(&self, tab_id: &str) {
        self.read(tab_id, || {});
    }

    fn read(&self, tab_id: &str, done: impl FnOnce() + Send + 'static) {
        let Ok(webview) = self.webview(tab_id) else {
            return;
        };
        let (tabs, tab_id) = (self.clone(), tab_id.to_string());
        page::read(&webview, move |page| {
            tabs.update(&tab_id, |tab| {
                // A page that couldn't load leaves its address, to try again.
                if tab.load_error.is_none() {
                    tab.url = page.url.filter(|url| url != BLANK);
                }
                tab.title = page.title.filter(|title| !title.trim().is_empty());
                tab.is_loading = page.is_loading;
                tab.can_go_back = page.can_go_back;
                tab.can_go_forward = page.can_go_forward;
            });
            done();
        });
    }

    /// Makes a tab the one its chat used last.
    fn select(&self, tab_id: &str) -> Option<String> {
        let mut state = self.state();
        let tab = state.tabs.iter().find(|tab| tab.view.id == tab_id)?;
        let chat_id = tab.view.chat_id.clone();
        state.current.insert(chat_id.clone(), tab_id.to_string());
        Some(chat_id)
    }

    /// Gives the tabs of a chat to another one.
    fn adopt(&self, from: &str, to: &str) {
        {
            let mut state = self.state();
            for tab in &mut state.tabs {
                if tab.view.chat_id == from {
                    tab.view.chat_id = to.to_string();
                }
            }
            if let Some(current) = state.current.remove(from) {
                state.current.insert(to.to_string(), current);
            }
        }
        self.announce(to);
    }

    /// Puts the tab on screen in its space, and hides the others.
    fn place(&self, tab_id: &str, area: Bounds) -> Result<(), String> {
        let (others, webview, view) = {
            let mut state = self.state();
            state.placed = Some((tab_id.to_string(), area));
            let others: Vec<Webview> = state
                .tabs
                .iter()
                .filter(|tab| tab.view.id != tab_id)
                .map(|tab| tab.webview.clone())
                .collect();
            let tab = state
                .tabs
                .iter()
                .find(|tab| tab.view.id == tab_id)
                .ok_or(CLOSED)?;
            (others, tab.webview.clone(), tab.view.clone())
        };
        for other in others {
            other.hide().map_err(failed)?;
        }
        fit(&webview, area, &view)?;
        webview.show().map_err(failed)
    }

    /// Makes a page look bigger or smaller, besides what its size asks for.
    fn zoom(&self, tab_id: &str, step: ZoomStep) -> Result<(), String> {
        let webview = self.webview(tab_id)?;
        self.update(tab_id, |tab| {
            let next = match step {
                ZoomStep::In => ZOOMS.iter().find(|zoom| **zoom > tab.zoom),
                ZoomStep::Out => ZOOMS.iter().rfind(|zoom| **zoom < tab.zoom),
                ZoomStep::Reset => Some(&1.0),
            };
            tab.zoom = next.copied().unwrap_or(tab.zoom);
        });
        self.fit(tab_id, &webview)
    }

    /// Gives a tab the size and the zoom it has to have in the space there is.
    fn fit(&self, tab_id: &str, webview: &Webview) -> Result<(), String> {
        let (view, area) = {
            let state = self.state();
            let tab = state.tabs.iter().find(|tab| tab.view.id == tab_id);
            let area = state.placed.as_ref().map_or(UNSEEN_AREA, |(_, area)| *area);
            (tab.ok_or(CLOSED)?.view.clone(), area)
        };
        fit(webview, area, &view)
    }

    /// Closes what is left of a workspace that was removed, with its sessions.
    pub async fn forget_workspace(&self, workspace: &str) -> Result<(), String> {
        for tab in self.tabs(&format!("{DRAFT}{workspace}")) {
            self.close(&tab.id).await?;
        }
        match page::data_store(workspace) {
            Some(store) => self.app.remove_profile(store).await.map_err(failed),
            None => Ok(()),
        }
    }

    /// Tells the interface what is under the pointer, to open its menu there.
    fn open_menu(&self, tab_id: &str, press: Press) {
        let (tabs, tab_id) = (self.clone(), tab_id.to_string());
        tauri::async_runtime::spawn(async move {
            let Ok(webview) = tabs.webview(&tab_id) else {
                return;
            };
            // A page that doesn't answer still has the menu of every page.
            let place = page::place_at(&webview, press.in_page.x, press.in_page.y);
            let place = PagePlace {
                x: press.in_window.x,
                y: press.in_window.y,
                ..place.await.unwrap_or_default()
            };
            emit(&tabs.app, AppEvent::PageMenu { tab_id, place });
        });
    }

    /// Does what the Edit menu does in a page, which the menu of the interface had hidden.
    pub fn edit(&self, tab_id: &str, edit: Edit) -> Result<(), String> {
        let webview = self.webview(tab_id)?;
        webview.show().map_err(failed)?;
        editing::edit(&webview, edit).map_err(|error| failed(error.detail))
    }

    async fn photograph(&self, tab_id: &str, max_width: u32) -> Result<Vec<u8>, String> {
        page::photo(&self.webview(tab_id)?, max_width).await
    }

    /// Takes the browser off the screen. The pages go on.
    fn hide(&self) -> Result<(), String> {
        let placed = self.state().placed.clone();
        match placed.map(|(tab_id, _)| self.webview(&tab_id)) {
            Some(Ok(webview)) => webview.hide().map_err(failed),
            _ => Ok(()),
        }
    }
}

impl Browser for Tabs {
    fn tabs(&self, chat_id: &str) -> Vec<BrowserTab> {
        self.state()
            .tabs
            .iter()
            .filter(|tab| tab.view.chat_id == chat_id)
            .map(|tab| tab.view.clone())
            .collect()
    }

    fn current(&self, chat_id: &str) -> Option<BrowserTab> {
        let state = self.state();
        let id = state.current.get(chat_id)?;
        let tab = state.tabs.iter().find(|tab| tab.view.id == *id)?;
        Some(tab.view.clone())
    }

    fn refresh<'a>(&'a self, tab_id: &'a str) -> Answer<'a, ()> {
        Box::pin(async move {
            let (sender, receiver) = oneshot::channel();
            self.read(tab_id, move || {
                let _ = sender.send(());
            });
            receiver.await.map_err(|_| CLOSED.to_string())
        })
    }

    fn pages_shown(&self, tab_id: &str) -> u64 {
        let state = self.state();
        let tab = state.tabs.iter().find(|tab| tab.view.id == tab_id);
        tab.map_or(0, |tab| tab.pages_shown)
    }

    fn open<'a>(
        &'a self,
        chat_id: &'a str,
        url: Option<Url>,
        show: bool,
    ) -> Answer<'a, BrowserTab> {
        Box::pin(self.create(chat_id, url, show, false))
    }

    fn show(&self, tab_id: &str) {
        if let Some(chat_id) = self.select(tab_id) {
            let tab_id = tab_id.to_string();
            emit(&self.app, AppEvent::BrowserShown { chat_id, tab_id });
        }
    }

    fn navigate<'a>(&'a self, tab_id: &'a str, url: Url) -> Answer<'a, ()> {
        Box::pin(async move {
            let webview = self.webview(tab_id)?;
            self.update(tab_id, |tab| {
                tab.is_loading = true;
                tab.load_error = None;
                tab.url = Some(url.to_string());
            });
            webview.navigate(url).map_err(failed)
        })
    }

    fn reload(&self, tab_id: &str) {
        if let Ok(webview) = self.webview(tab_id) {
            page::go(&webview, page::Move::Reload);
        }
    }

    fn close<'a>(&'a self, tab_id: &'a str) -> Answer<'a, ()> {
        Box::pin(async move {
            page::forget(&self.webview(tab_id)?, tab_id);
            self.forget_downloads(tab_id);
            let (webview, chat_id) = {
                let mut state = self.state();
                let index = state
                    .tabs
                    .iter()
                    .position(|tab| tab.view.id == tab_id)
                    .ok_or(CLOSED)?;
                let Tab { view, webview, .. } = state.tabs.remove(index);
                let left = state.tabs.iter().rev();
                let next = left
                    .filter(|tab| tab.view.chat_id == view.chat_id)
                    .map(|tab| tab.view.id.clone())
                    .next();
                if state.current.get(&view.chat_id).map(String::as_str) == Some(tab_id) {
                    match next {
                        Some(next) => state.current.insert(view.chat_id.clone(), next),
                        None => state.current.remove(&view.chat_id),
                    };
                }
                (webview, view.chat_id)
            };
            webview.close().map_err(failed)?;
            self.announce(&chat_id);
            Ok(())
        })
    }

    fn run<'a>(&'a self, tab_id: &'a str, function: &'a str, input: Value) -> Answer<'a, Value> {
        Box::pin(async move {
            let webview = self.webview(tab_id)?;
            page::run(&webview, function, &input).await
        })
    }

    fn evaluate<'a>(&'a self, tab_id: &'a str, body: &'a str) -> Answer<'a, Value> {
        Box::pin(async move {
            let webview = self.webview(tab_id)?;
            page::evaluate(&webview, body).await
        })
    }

    fn hover<'a>(&'a self, tab_id: &'a str, x: f64, y: f64) -> Answer<'a, ()> {
        Box::pin(async move {
            page::hover(&self.webview(tab_id)?, x, y);
            Ok(())
        })
    }

    fn screenshot<'a>(&'a self, tab_id: &'a str, max_width: u32) -> Answer<'a, Vec<u8>> {
        Box::pin(async move { page::screenshot(&self.webview(tab_id)?, max_width).await })
    }

    fn set_viewport<'a>(&'a self, tab_id: &'a str, viewport: Viewport) -> Answer<'a, ()> {
        Box::pin(async move {
            let webview = self.webview(tab_id)?;
            self.update(tab_id, |tab| tab.viewport = viewport);
            self.fit(tab_id, &webview)
        })
    }

    fn set_color_scheme<'a>(&'a self, tab_id: &'a str, scheme: ColorScheme) -> Answer<'a, ()> {
        Box::pin(async move {
            page::set_color_scheme(&self.webview(tab_id)?, scheme);
            Ok(())
        })
    }

    fn answer_dialog<'a>(
        &'a self,
        tab_id: &'a str,
        accept: bool,
        text: Option<String>,
    ) -> Answer<'a, ()> {
        Box::pin(async move {
            page::answer_dialog(&self.webview(tab_id)?, tab_id, accept, text);
            self.update(tab_id, |tab| tab.dialog = None);
            Ok(())
        })
    }

    fn start_recording<'a>(&'a self, tab_id: &'a str) -> Answer<'a, ()> {
        Box::pin(async move {
            let webview = self.webview(tab_id)?;
            let id = tab_id.to_string();
            let has_started = page::picture(&webview, recording::MAX_WIDTH, move |image| {
                image.is_some_and(|image| recording::start(&id, image))
            });
            if !has_started.await? {
                return Err("The recording could not start.".to_string());
            }
            self.update(tab_id, |tab| tab.is_recording = true);
            let id = tab_id.to_string();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(recording::FRAME_INTERVAL).await;
                    let id = id.clone();
                    let goes_on = page::picture(&webview, recording::MAX_WIDTH, move |image| {
                        image.is_none_or(|image| recording::add_frame(&id, image))
                    });
                    if !goes_on.await.unwrap_or(false) {
                        return;
                    }
                }
            });
            Ok(())
        })
    }

    fn stop_recording<'a>(&'a self, tab_id: &'a str) -> Answer<'a, Vec<u8>> {
        Box::pin(async move {
            let video = page::stop_recording(&self.webview(tab_id)?, tab_id).await;
            self.update(tab_id, |tab| tab.is_recording = false);
            video
        })
    }
}

/// A dialog of a page, for [`page::listen`].
type Dialog = Option<PageDialog>;
