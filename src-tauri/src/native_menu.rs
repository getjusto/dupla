//! The menu of the app, at the top of the screen of a Mac.

use objc2::ClassType as _;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::NSObjectProtocol as _;
use objc2_web_kit::WKWebView;
use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager as _, Result, Wry};

use crate::MAIN;
use crate::finder::with_interface;
use crate::menu::{CLOSE_TAB, CLOSE_WINDOW, FIND, act};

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
    let Some(interface) = app.get_webview(MAIN).filter(|_| action == FIND) else {
        act(app, action, false);
        return;
    };
    let app = app.clone();
    let result = with_interface(&interface, move |view, _| {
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
        act(&app, FIND, is_in_page);
    });
    if let Err(error) = result {
        tracing::warn!(%error, "Could not find who has the keyboard");
    }
}
