//! The menu of the app. Its shortcuts also work while a page of the browser has the keyboard,
//! where the interface doesn't hear them.

use objc2::ClassType as _;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::NSObjectProtocol as _;
use objc2_web_kit::WKWebView;
use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter as _, EventTarget, Manager as _, Result, Wry};

use crate::browser::popups;
use crate::finder::with_interface;
use crate::{MAIN, closing};

/// Name of the event that tells the interface what was chosen. Its actions are in
/// `src/lib/menu.ts`.
const MENU_EVENT: &str = "menu-action";
const CLOSE_TAB: &str = "closeTab";
const CLOSE_WINDOW: &str = "closeWindow";
const FIND: &str = "find";
/// The same keys, while a page has the keyboard.
const FIND_IN_PAGE: &str = "findInPage";
/// These write in the interface: it needs the keyboard.
const WRITING_ACTIONS: [&str; 6] = [
    "newChat",
    "search",
    "files",
    "newTab",
    "address",
    "chooseModel",
];

pub fn build(app: &AppHandle) -> Result<Menu<Wry>> {
    let item = |id: &str, text: &str, keys: &str| {
        MenuItem::with_id(
            app,
            id,
            text,
            true,
            Some(keys).filter(|keys| !keys.is_empty()),
        )
    };
    let line = || PredefinedMenuItem::separator(app);
    let package = app.package_info();
    let about = AboutMetadata {
        name: Some(package.name.clone()),
        version: Some(package.version.to_string()),
        copyright: app.config().bundle.copyright.clone(),
        ..Default::default()
    };
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                &package.name,
                true,
                &[
                    &PredefinedMenuItem::about(app, Some("Acerca de Dupla"), Some(about))?,
                    &item("checkUpdates", "Buscar actualizaciones…", "")?,
                    &line()?,
                    &item("settings", "Configuración…", "Cmd+,")?,
                    &line()?,
                    &PredefinedMenuItem::hide(app, Some("Ocultar Dupla"))?,
                    &PredefinedMenuItem::hide_others(app, Some("Ocultar otros"))?,
                    &PredefinedMenuItem::show_all(app, Some("Mostrar todo"))?,
                    &line()?,
                    &PredefinedMenuItem::quit(app, Some("Salir de Dupla"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Archivo",
                true,
                &[
                    &item("newChat", "Nuevo chat", "Cmd+N")?,
                    &item("newTab", "Nueva pestaña", "Cmd+T")?,
                    &line()?,
                    &item("print", "Imprimir…", "Cmd+P")?,
                    &line()?,
                    &item(CLOSE_TAB, "Cerrar pestaña", "Cmd+W")?,
                    &item(CLOSE_WINDOW, "Cerrar ventana", "Cmd+Shift+W")?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edición",
                true,
                &[
                    &PredefinedMenuItem::undo(app, Some("Deshacer"))?,
                    &PredefinedMenuItem::redo(app, Some("Rehacer"))?,
                    &line()?,
                    &PredefinedMenuItem::cut(app, Some("Cortar"))?,
                    &PredefinedMenuItem::copy(app, Some("Copiar"))?,
                    &PredefinedMenuItem::paste(app, Some("Pegar"))?,
                    &PredefinedMenuItem::select_all(app, Some("Seleccionar todo"))?,
                    &line()?,
                    &item("search", "Buscar…", "Cmd+K")?,
                    &item(FIND, "Buscar aquí", "Cmd+F")?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Visualización",
                true,
                &[
                    &item("toggleSidebar", "Mostrar u ocultar chats", "Cmd+B")?,
                    &item("togglePanel", "Mostrar u ocultar navegador", "Cmd+J")?,
                    &item("widenPanel", "Ampliar navegador", "Cmd+Shift+J")?,
                    &item("files", "Mostrar archivos", "Cmd+Shift+A")?,
                    &line()?,
                    &item("chooseModel", "Elegir modelo", "Cmd+Shift+M")?,
                    &line()?,
                    &PredefinedMenuItem::fullscreen(app, Some("Pantalla completa"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Navegador",
                true,
                &[
                    &item("address", "Ir a una dirección", "Cmd+L")?,
                    &item("reload", "Actualizar", "Cmd+R")?,
                    &line()?,
                    &item("back", "Atrás", "Cmd+[")?,
                    &item("forward", "Adelante", "Cmd+]")?,
                    &line()?,
                    &item("zoomIn", "Acercar", "Cmd+NumAdd")?,
                    &item("zoomOut", "Alejar", "Cmd+-")?,
                    &item("zoomReset", "Tamaño original", "Cmd+0")?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Ventana",
                true,
                &[
                    &PredefinedMenuItem::minimize(app, Some("Minimizar"))?,
                    &PredefinedMenuItem::maximize(app, Some("Ampliar"))?,
                ],
            )?,
        ],
    )
}

pub fn choose(app: &AppHandle, event: &MenuEvent) {
    let action = event.id().as_ref();
    if [CLOSE_TAB, CLOSE_WINDOW].contains(&action) && popups::close_focused(app) {
        return;
    }
    if action == CLOSE_WINDOW {
        closing::hide_window(app);
        return;
    }
    if action == FIND
        && let Some(interface) = app.get_webview(MAIN)
    {
        let app = app.clone();
        let result = with_interface(&interface.clone(), move |view, _| {
            let is_in_page = view
                .window()
                .and_then(|window| window.firstResponder())
                .is_some_and(|with_keyboard| {
                    with_keyboard.isKindOfClass(WKWebView::class())
                        && !std::ptr::eq(
                            Retained::as_ptr(&with_keyboard).cast::<NSView>(),
                            std::ptr::from_ref(view),
                        )
                });
            let _ = interface.set_focus();
            tell(&app, if is_in_page { FIND_IN_PAGE } else { FIND });
        });
        if let Err(error) = result {
            tracing::warn!(%error, "Could not find who has the keyboard");
        }
        return;
    }
    if WRITING_ACTIONS.contains(&action)
        && let Some(interface) = app.get_webview(MAIN)
    {
        let _ = interface.set_focus();
    }
    tell(app, action);
}

fn tell(app: &AppHandle, action: &str) {
    if let Err(error) = app.emit_to(EventTarget::webview(MAIN), MENU_EVENT, action) {
        tracing::error!(%error, "Could not tell the interface what was chosen in the menu");
    }
}
