//! The app updates itself: it looks for its next version, downloads it without asking, and puts it
//! in its place when the person leaves the app or asks to restart it. Not before: the Mac would be
//! running a program that isn't the one in its folder.
//!
//! Only the published copies do it. `tauri.release.conf.json` has where they look and the key that
//! signs what they accept (`docs/releasing.md`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use dupla_core::model::{AppEvent, AppUpdate};
use tauri::{AppHandle, Manager as _};
use tauri_plugin_updater::{Error, Update, UpdaterExt as _};

use crate::{closing, texts};

#[cfg_attr(windows, path = "windows/new_version.rs")]
#[cfg_attr(target_os = "macos", path = "new_version.rs")]
mod new_version;

const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);

pub struct Updates {
    /// The folder of the app. `None` in a copy that doesn't update itself.
    bundle: Option<PathBuf>,
    state: Mutex<AppUpdate>,
    /// The next version, until it takes the place of this one.
    ready: Mutex<Option<Download>>,
    /// Two looks at the same time would download it twice.
    looking: tokio::sync::Mutex<()>,
    is_restarting: AtomicBool,
}

struct Download {
    update: Update,
    package: Vec<u8>,
}

/// Starts to look for new versions, in the copies that do it.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let is_published = app.config().plugins.0.contains_key("updater");
    let program = tauri::process::current_binary(&app.env())?;
    let bundle = new_version::place_of(&program).filter(|_| is_published);
    let updates_itself = bundle.is_some();
    app.manage(Updates {
        bundle,
        state: Mutex::new(AppUpdate::Checking),
        ready: Mutex::new(None),
        looking: tokio::sync::Mutex::new(()),
        is_restarting: AtomicBool::new(false),
    });
    if updates_itself {
        app.plugin(tauri_plugin_updater::Builder::new().build())?;
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                look(&app).await;
                tokio::time::sleep(CHECK_EVERY).await;
            }
        });
    }
    Ok(())
}

/// Looks for the next version and, if there is one, leaves it ready.
pub async fn look(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let Some(bundle) = &updates.bundle else {
        return;
    };
    let _only_one = updates.looking.lock().await;
    if new_version::is_read_only(bundle) {
        updates.show(app, AppUpdate::Misplaced);
        return;
    }
    if let Err(error) = updates.get_ready(app).await {
        tracing::warn!(%error, "Could not get the next version of the app");
        updates.show(app, AppUpdate::Failed);
    }
}

/// Changes to the next version now. If an assistant is working, asks first.
pub fn restart(app: &AppHandle) {
    let asked = app.clone();
    let shown = app.run_on_main_thread(move || {
        if asked
            .state::<Updates>()
            .is_restarting
            .swap(true, Ordering::Relaxed)
        {
            return;
        }
        if closing::can_stop_assistants(&asked, texts::RESTART_BODY, texts::RESTART) {
            tauri::async_runtime::spawn(change_and_open(asked));
        } else {
            asked
                .state::<Updates>()
                .is_restarting
                .store(false, Ordering::Relaxed);
        }
    });
    if let Err(error) = shown {
        tracing::error!(%error, "Could not restart the app");
    }
}

async fn change_and_open(app: AppHandle) {
    closing::stop_assistants(&app).await;
    let changing = app.clone();
    // It can wait for the password of the Mac.
    let change = move || changing.state::<Updates>().install(true);
    let changed = match tauri::async_runtime::spawn_blocking(change).await {
        Ok(changed) => changed.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    let updates = app.state::<Updates>();
    if let Err(error) = changed {
        tracing::error!(%error, "Could not change to the next version");
        updates.show(&app, AppUpdate::Failed);
        updates.is_restarting.store(false, Ordering::Relaxed);
        crate::show_window(&app);
        return;
    }
    if let Some(bundle) = &updates.bundle {
        new_version::open_after_exit(bundle);
    }
    app.exit(0);
}

impl Updates {
    /// `None` in a copy that doesn't update itself.
    pub fn state(&self) -> Option<AppUpdate> {
        self.bundle.as_ref().map(|_| lock(&self.state).clone())
    }

    /// The person leaves: the next time they open the app, it is the new one.
    pub fn install_on_exit(&self) {
        // Nobody expects to be asked for a password when leaving.
        if !self
            .bundle
            .as_deref()
            .is_some_and(new_version::is_replaceable)
        {
            return;
        }
        if let Err(error) = self.install(false) {
            tracing::error!(%error, "Could not change to the next version when leaving");
        }
    }

    async fn get_ready(&self, app: &AppHandle) -> Result<(), Error> {
        self.show(app, AppUpdate::Checking);
        let updater = app.updater_builder().timeout(CHECK_TIMEOUT).build()?;
        let Some(mut update) = updater.check().await? else {
            // The one that was ready can have been withdrawn.
            *lock(&self.ready) = None;
            self.show(app, AppUpdate::Current);
            return Ok(());
        };
        let version = update.version.clone();
        if !self.is_ready(&version) {
            let downloading = version.clone();
            self.show(
                app,
                AppUpdate::Downloading {
                    version: downloading,
                },
            );
            update.timeout = Some(DOWNLOAD_TIMEOUT);
            let package = update.download(|_, _| {}, || {}).await?;
            *lock(&self.ready) = Some(Download { update, package });
        }
        self.show(app, AppUpdate::Ready { version });
        Ok(())
    }

    fn is_ready(&self, version: &str) -> bool {
        lock(&self.ready)
            .as_ref()
            .is_some_and(|ready| ready.update.version == version)
    }

    /// `opens` when the person wants to go on in the new one.
    fn install(&self, opens: bool) -> Result<(), Error> {
        let ready = lock(&self.ready).take();
        ready.map_or(Ok(()), |ready| {
            new_version::install(&ready.update, ready.package, opens)
        })
    }

    fn show(&self, app: &AppHandle, update: AppUpdate) {
        // What is ready stays so while the app looks for something newer.
        if lock(&self.ready).is_some() && !matches!(update, AppUpdate::Ready { .. }) {
            return;
        }
        lock(&self.state).clone_from(&update);
        crate::emit(app, AppEvent::AppUpdate { update });
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
