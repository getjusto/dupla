//! The notices of Windows: an answer ended, or an assistant needs the person. Only while they are
//! in another app.

use std::sync::OnceLock;

use dupla_core::core::Notice;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager, ToastNotifier};
use windows::core::{HSTRING, IInspectable, Ref, Result};

use crate::texts;

/// The name of the app for Windows: the one its installer gives to its icon in the start menu.
/// Without that icon, as in development, there are no notices.
const APP: &str = "com.getjusto.dupla";
/// All of them are of the same group.
const GROUP: &str = "chats";

/// What to do with the chat of a notice that was chosen.
static ON_CHOICE: OnceLock<Box<dyn Fn(String) + Send + Sync>> = OnceLock::new();

/// `on_choice` gets the chat of each notice the person chooses.
pub fn listen(on_choice: impl Fn(String) + Send + Sync + 'static) {
    let _ = ON_CHOICE.set(Box::new(on_choice));
}

/// Windows lets every app give notices, until the person says otherwise in its settings.
pub fn ask_permission() {}

/// Shows a notice. Another one of the same chat takes its place.
pub fn show(notice: &Notice) {
    if let Err(error) = give(notice) {
        tracing::info!(%error, "Could not show a notice");
    }
}

fn notifier() -> Result<ToastNotifier> {
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))
}

fn give(notice: &Notice) -> Result<()> {
    let page = XmlDocument::new()?;
    page.LoadXml(&HSTRING::from(
        "<toast><visual><binding template=\"ToastGeneric\"><text/><text/></binding></visual></toast>",
    ))?;
    // As text and never as part of the page: it is what somebody wrote.
    let places = page.GetElementsByTagName(&HSTRING::from("text"))?;
    for (index, text) in [&*notice.title, texts::notice(&notice.kind)]
        .iter()
        .enumerate()
    {
        let text = page.CreateTextNode(&HSTRING::from(*text))?;
        places.Item(index as u32)?.AppendChild(&text)?;
    }
    let toast = ToastNotification::CreateToastNotification(&page)?;
    toast.SetTag(&HSTRING::from(tag_of(&notice.chat_id)))?;
    toast.SetGroup(&HSTRING::from(GROUP))?;
    let chat = notice.chat_id.clone();
    let chosen = move |_: Ref<'_, ToastNotification>, _: Ref<'_, IInspectable>| {
        if let Some(on_choice) = ON_CHOICE.get() {
            on_choice(chat.clone());
        }
        Ok(())
    };
    toast.Activated(&TypedEventHandler::new(chosen))?;
    notifier()?.Show(&toast)
}

/// Windows takes names of up to 64 letters.
fn tag_of(chat_id: &str) -> String {
    chat_id.chars().take(64).collect()
}

/// The person is here again: what they say is on the screen.
pub fn clear() {
    let cleared = ToastNotificationManager::History()
        .and_then(|history| history.ClearWithId(&HSTRING::from(APP)));
    if let Err(error) = cleared {
        tracing::debug!(%error, "Could not take the notices away");
    }
}
