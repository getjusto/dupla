//! The notices of the Mac: an answer ended, or an assistant needs the person. Only while they are
//! in another app.

use std::sync::{Once, OnceLock};

use block2::RcBlock;
use dupla_core::core::Notice;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass as _, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
    UNNotificationResponse, UNNotificationSound, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};

use crate::texts;

/// What to do with the chat of a notice that was chosen.
type OnChoice = Box<dyn Fn(String) + Send + Sync>;

define_class!(
    // SAFETY: `NSObject` has no requirements for its subclasses.
    #[unsafe(super(NSObject))]
    #[name = "DuplaNotices"]
    #[ivars = OnChoice]
    struct Choices;

    unsafe impl NSObjectProtocol for Choices {}

    unsafe impl UNUserNotificationCenterDelegate for Choices {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn chosen(
            &self,
            _: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &block2::DynBlock<dyn Fn()>,
        ) {
            let chat = response.notification().request().identifier();
            (self.ivars())(chat.to_string());
            done.call(());
        }
    }
);

struct Center {
    center: Retained<UNUserNotificationCenter>,
    /// The center doesn't keep it.
    _choices: Retained<Choices>,
}

// SAFETY: the center can be used from any thread, and what hears the choices is `Send` and `Sync`.
unsafe impl Send for Center {}
// SAFETY: as above.
unsafe impl Sync for Center {}

static CENTER: OnceLock<Option<Center>> = OnceLock::new();

/// `None` without an app around the program, as in development: there the center doesn't exist.
fn center() -> Option<&'static UNUserNotificationCenter> {
    CENTER.get()?.as_ref().map(|center| &*center.center)
}

/// `on_choice` gets the chat of each notice the person chooses, also one of the last time.
pub fn listen(on_choice: impl Fn(String) + Send + Sync + 'static) {
    CENTER.get_or_init(|| {
        NSBundle::mainBundle().bundleIdentifier()?;
        let choices = Choices::alloc().set_ivars(Box::new(on_choice) as OnChoice);
        // SAFETY: the initializer of `NSObject`.
        let choices: Retained<Choices> = unsafe { msg_send![super(choices), init] };
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.setDelegate(Some(ProtocolObject::from_ref(&*choices)));
        Some(Center {
            center,
            _choices: choices,
        })
    });
}

/// The Mac asks the person if they want notices. Only the first time.
pub fn ask_permission() {
    static ASKED: Once = Once::new();
    if let Some(center) = center() {
        ASKED.call_once(|| {
            let answered = RcBlock::new(|is_allowed: Bool, error: *mut NSError| {
                if !is_allowed.as_bool() {
                    // SAFETY: null, or a live error.
                    let error = unsafe { error.as_ref() }.map(ToString::to_string);
                    tracing::info!(?error, "There won't be notices");
                }
            });
            let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound;
            center.requestAuthorizationWithOptions_completionHandler(options, &answered);
        });
    }
}

/// Shows a notice. Another one of the same chat takes its place.
pub fn show(notice: &Notice) {
    let Some(center) = center() else {
        return;
    };
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&notice.title));
    content.setBody(&NSString::from_str(texts::notice(&notice.kind)));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&notice.chat_id),
        &content,
        None,
    );
    let added = RcBlock::new(|error: *mut NSError| {
        // SAFETY: null, or a live error.
        if let Some(error) = unsafe { error.as_ref() } {
            tracing::warn!(%error, "Could not show a notice");
        }
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&added));
}

/// The person is here again: what they say is on the screen.
pub fn clear() {
    if let Some(center) = center() {
        center.removeAllDeliveredNotifications();
    }
}
