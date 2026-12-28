//! What the Mac shows by itself, out of the window: its dialogs and its notices.

use dupla_core::core::NoticeKind;
use dupla_core::error::ErrorCode;

/// Why the Mac doesn't sleep, for who looks at it in Activity Monitor.
pub const AWAKE: &str = "Hay un asistente trabajando";

pub const QUIT: &str = "Salir";
pub const CANCEL: &str = "Cancelar";

/// Asked when the person leaves with `count` assistants working.
pub fn quit_title(count: usize) -> String {
    match count {
        1 => "Hay un asistente trabajando".to_string(),
        count => format!("Hay {count} asistentes trabajando"),
    }
}

pub const QUIT_BODY: &str = "Si sales ahora, el trabajo se detiene. Lo que ya se hizo queda \
    guardado y puedes retomarlo después. Para no detenerlo, cierra solo la ventana.";

pub const RESTART: &str = "Reiniciar";

/// Asked, with the same title, when the person restarts the app to update it.
pub const RESTART_BODY: &str = "Si reinicias ahora, el trabajo se detiene. Lo que ya se hizo queda \
    guardado y puedes retomarlo después. Si prefieres no detenerlo, la actualización se instalará \
    sola cuando salgas de Dupla.";

/// The app can't open its data.
pub fn start_error(code: ErrorCode) -> (&'static str, &'static str) {
    match code {
        ErrorCode::DatabaseTooNew => (
            "Tus datos son de una versión más nueva",
            "Instala la última versión de Dupla para abrirlos.",
        ),
        ErrorCode::DatabaseDamaged => (
            "No se pudieron abrir tus datos",
            "Están dañados y no hay una copia que funcione. No borramos nada: siguen en la \
                carpeta de Dupla de este Mac.",
        ),
        _ => (
            "Dupla no se pudo abrir",
            "Cierra otras apps, revisa que haya espacio en tu Mac y ábrela de nuevo.",
        ),
    }
}

pub fn notice(kind: &NoticeKind) -> &str {
    match kind {
        NoticeKind::Answered(text) if text.is_empty() => "Terminó",
        NoticeKind::Answered(text) | NoticeKind::Question(text) => text,
        NoticeKind::Failed => "No pudo terminar",
        NoticeKind::Approval => "Necesita tu aprobación",
    }
}
