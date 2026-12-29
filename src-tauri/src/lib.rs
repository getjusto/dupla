//! The window of Dupla: connects the interface to `dupla-core`.

// What talks to the system has a file for each one, with the same functions. The ones of Windows
// are in `windows`.
#[cfg_attr(windows, path = "windows/awake.rs")]
mod awake;
mod browser;
mod closing;
mod commands;
#[cfg_attr(windows, path = "windows/dialogs.rs")]
mod dialogs;
#[cfg_attr(windows, path = "windows/editing.rs")]
mod editing;
#[cfg_attr(windows, path = "windows/finder.rs")]
mod finder;
#[cfg_attr(windows, path = "windows/leaving.rs")]
mod leaving;
mod menu;
#[cfg(target_os = "macos")]
mod native_menu;
#[cfg_attr(windows, path = "windows/notices.rs")]
mod notices;
#[cfg(windows)]
#[path = "windows/picture.rs"]
mod picture;
#[cfg_attr(windows, path = "windows/printing.rs")]
mod printing;
#[cfg_attr(windows, path = "windows/right_click.rs")]
mod right_click;
#[cfg(windows)]
#[path = "windows/shortcuts.rs"]
mod shortcuts;
#[cfg_attr(windows, path = "windows/texts.rs")]
mod texts;
mod updates;
#[cfg_attr(windows, path = "windows/window_place.rs")]
mod window_place;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use awake::Awake;
use browser::Tabs;
use dupla_core::app::Dupla;
use dupla_core::browser::Browser;
use dupla_core::core::{Host, Notice, NoticeKind};
use dupla_core::error::{AppError, Result};
use dupla_core::model::AppEvent;
use tauri::{
    AppHandle, Emitter as _, EventTarget, Manager as _, RunEvent, UserAttentionType, WindowEvent,
};
use tauri_plugin_deep_link::DeepLinkExt as _;
use tauri_plugin_opener::OpenerExt as _;
use tracing_subscriber::EnvFilter;
use updates::Updates;

/// Label of the window and of the webview with the interface.
const MAIN: &str = "main";
/// Name of the event that carries every [`AppEvent`] to the interface.
const APP_EVENT: &str = "app-event";

struct Window {
    app: AppHandle,
    tabs: Tabs,
    awake: Awake,
}

/// Sends an event to the interface, and only there: the pages of the browser must not hear it.
fn emit(app: &AppHandle, event: AppEvent) {
    if let Err(error) = app.emit_to(EventTarget::webview(MAIN), APP_EVENT, event) {
        tracing::error!(%error, "Could not send an event to the interface");
    }
}

impl Host for Window {
    fn emit(&self, event: AppEvent) {
        if let AppEvent::ChatChanged { chat } = &event {
            self.awake.watch(chat);
            // The person just sent something: now they know what the notices are for.
            if chat.running {
                notices::ask_permission();
            }
        }
        emit(&self.app, event);
    }

    fn notify(&self, notice: Notice) {
        let window = self.app.get_window(MAIN);
        // The interface already tells it.
        if window.is_some_and(|window| window.is_focused().unwrap_or(true)) {
            return;
        }
        notices::show(&notice);
        // Without notices, the icon of the app is all there is.
        if matches!(notice.kind, NoticeKind::Approval | NoticeKind::Question(_)) {
            self.ask_for_attention();
        }
    }

    fn browser(&self) -> Arc<dyn Browser> {
        Arc::new(self.tabs.clone())
    }

    fn open_url(&self, url: &str) -> Result<()> {
        let url = Dupla::web_address(url)?;
        self.app
            .opener()
            .open_url(url, None::<&str>)
            .map_err(AppError::internal)
    }

    fn trash(&self, path: &Path) -> Result<PathBuf> {
        finder::trash(path)
    }
}

impl Window {
    /// Makes the icon of the app call the person while the assistant waits.
    fn ask_for_attention(&self) {
        if let Some(window) = self.app.get_window(MAIN) {
            let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        }
    }
}

/// Something outside the window that brings the person to a place of the app.
#[derive(Debug)]
enum Arrival {
    Link(String),
    /// The notice of a chat.
    Chat(String),
}

/// What arrived before the interface was ready to show it. `None` since it is.
#[derive(Debug)]
struct Arrivals(Mutex<Option<Vec<Arrival>>>);

impl Arrivals {
    fn new() -> Self {
        Self(Mutex::new(Some(Vec::new())))
    }

    fn take(&self) -> Vec<Arrival> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .unwrap_or_default()
    }
}

/// Shows what arrived, or keeps it until the interface is ready.
fn arrive(app: &AppHandle, arrival: Arrival) {
    show_window(app);
    if let Some(early) = &mut *app
        .state::<Arrivals>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
    {
        early.push(arrival);
        return;
    }
    open(&app.state::<Arc<Dupla>>(), &arrival);
}

fn open(app: &Dupla, arrival: &Arrival) {
    match arrival {
        Arrival::Link(link) => app.open_link(link),
        Arrival::Chat(id) => app.open_chat(id),
    }
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_window(MAIN) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .init();
    let builder = tauri::Builder::default()
        // First: a second copy hands its link to this one and ends.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }))
        .plugin(tauri_plugin_deep_link::init())
        // Without the script it adds to every page, which would change the links of the sites.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == MAIN => {
                api.prevent_close();
                leaving::close_window(window.app_handle());
            }
            WindowEvent::Focused(true) => notices::clear(),
            _ => {}
        })
        .manage(Arrivals::new())
        .setup(|app| {
            let handle = app.handle();
            // In Windows the other one goes with the person to every computer of their company:
            // this has gigabytes of programs.
            let data = if cfg!(windows) {
                app.path().app_local_data_dir()?
            } else {
                app.path().app_data_dir()?
            };
            let home = app.path().home_dir()?;
            let tabs = Tabs::new(handle.clone());
            app.manage(tabs.clone());
            let host: Arc<dyn Host> = Arc::new(Window {
                app: handle.clone(),
                tabs,
                awake: Awake::default(),
            });
            let started = tauri::async_runtime::block_on(Dupla::start(&data, &home, host));
            let dupla = started.unwrap_or_else(|error| {
                tracing::error!(%error, "Could not open the data");
                closing::tell_start_error(&error);
                std::process::exit(1);
            });
            app.manage(dupla);
            leaving::listen(handle);
            updates::start(handle)?;
            let choosing = handle.clone();
            notices::listen(move |chat| arrive(&choosing, Arrival::Chat(chat)));

            if let Some(window) = app.get_window(MAIN) {
                window_place::restore(&window);
                #[cfg(windows)]
                shortcuts::ignore_menu_key(&window)?;
            }
            show_window(handle);
            right_click::watch_presses();
            if let Some(interface) = app.get_webview(MAIN) {
                let handle = handle.clone();
                #[cfg(windows)]
                shortcuts::listen(&interface)?;
                // It has its own menus: this is only for where the interface hears nothing.
                right_click::listen(&interface, move |press| {
                    let (x, y) = (press.in_window.x, press.in_window.y);
                    emit(&handle, AppEvent::FrameMenu { x, y });
                })?;
            }

            let handle = handle.clone();
            let receive = move |links: Vec<tauri::Url>| {
                show_window(&handle);
                for link in links {
                    arrive(&handle, Arrival::Link(link.into()));
                }
            };
            // Windows starts the app with its link, before anybody could listen.
            #[cfg(windows)]
            if let Some(links) = app.deep_link().get_current()? {
                receive(links);
            }
            app.deep_link()
                .on_open_url(move |event| receive(event.urls()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            browser::commands::adopt_tabs,
            browser::commands::answer_page_dialog,
            browser::commands::browser_tabs,
            browser::commands::close_tab,
            browser::commands::find_in_tab,
            browser::commands::hide_browser,
            browser::commands::move_tab,
            browser::commands::navigate_tab,
            browser::commands::open_tab,
            browser::commands::photograph_tab,
            browser::commands::place_tab,
            browser::commands::print_tab,
            browser::commands::resize_tab,
            browser::commands::select_tab,
            browser::commands::zoom_tab,
            commands::activate_agent,
            commands::agent_models,
            commands::agent_status,
            commands::agent_folders,
            commands::choose_agent_folder,
            commands::answer,
            commands::app_version,
            commands::cancel_agent_setup,
            commands::cancel_mcp_setup,
            commands::cancel_project_setup,
            commands::change_agent_account,
            commands::change_project_account,
            commands::chat_items,
            commands::chats,
            commands::check_app_update,
            commands::choose_model,
            commands::close_window,
            commands::connect_mcp_server,
            commands::connect_project,
            commands::copy_files,
            commands::corrections,
            commands::create_attachment,
            commands::create_chat,
            commands::create_folder,
            commands::create_local_project,
            commands::decide,
            commands::delete_chat,
            commands::delete_files,
            commands::deleted_chats,
            commands::disconnect_mcp_server,
            commands::download_files,
            commands::edit,
            commands::erase_chat,
            commands::drag_files,
            commands::file_versions,
            commands::files,
            commands::finish_attachment,
            commands::install_project,
            commands::instructions,
            commands::keep_files,
            commands::move_files,
            commands::open_file,
            commands::open_terminal,
            commands::open_web,
            commands::open_workspace,
            commands::preference,
            commands::preview_project,
            commands::print_page,
            commands::read_document,
            commands::read_file,
            commands::read_link,
            commands::read_part,
            commands::read_sheets,
            commands::read_version,
            commands::ready,
            commands::recover_files,
            commands::remove_mcp_server,
            commands::remove_workspace,
            commands::rename_chat,
            commands::rename_file,
            commands::restart_to_update,
            commands::restore_chat,
            commands::resize_terminal,
            commands::restore_version,
            commands::resume_turn,
            commands::reveal_download,
            commands::reveal_file,
            commands::save_copy,
            commands::save_mcp_server,
            commands::save_pdf,
            commands::save_workbook,
            commands::search_chats,
            commands::send_message,
            commands::set_instructions,
            commands::set_preference,
            commands::share_files,
            commands::stop_turn,
            commands::thumbnail,
            commands::undo_deletion,
            commands::update_agent,
            commands::update_local_project,
            commands::workspaces,
            commands::write_attachment,
            commands::write_terminal,
        ]);
    #[cfg(target_os = "macos")]
    let builder = builder
        .menu(native_menu::build)
        .on_menu_event(|app, event| native_menu::choose(app, &event));
    match builder.build(tauri::generate_context!()) {
        Ok(app) => app.run(|app, event| match event {
            // The icon of the Dock.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => show_window(app),
            RunEvent::Exit => app.state::<Updates>().install_on_exit(),
            _ => {}
        }),
        Err(error) => {
            tracing::error!(%error, "Dupla could not start");
            std::process::exit(1);
        }
    }
}
