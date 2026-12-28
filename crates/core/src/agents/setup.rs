//! Activating an assistant: whatever is missing for it to answer, in one step for the person.
//! The program is installed or updated, and its own sign-in runs only when it has no session
//! that works.
//!
//! Both run what its maker publishes, as T3 Code does. The app only opens the page of the
//! sign-in, and when it ends it asks the program again whether it is ready.
//!
//! While the app is open it also looks for new versions of the programs, and installs them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::task::AbortHandle;

use super::claude::{self, Claude};
use super::codex_account;
use super::folder;
use super::install::{self, CLAUDE, CLAUDE_STABLE, CODEX, Program, Published, Release};
use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::model::{AgentAccount, AgentKind, AgentSetup, AgentStatus, AgentUpdate, AppEvent};

/// To download a program, or for the person to sign in.
const STEP_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Codex asks OpenAI about the account, and the interface waits.
const ACCOUNT_TIMEOUT: Duration = Duration::from_secs(5);
/// Between two looks for new versions.
const UPDATE_CHECK: Duration = Duration::from_secs(30 * 60);
/// After an update that the app started by itself and didn't work.
const UPDATE_RETRY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Default)]
pub struct Setups {
    /// What is being done for each assistant.
    open: Mutex<HashMap<AgentKind, Setup>>,
    /// The last version of each program, once its maker told it.
    releases: Mutex<HashMap<AgentKind, Release>>,
}

#[derive(Debug)]
struct Setup {
    state: AgentSetup,
    /// `None` once it failed.
    task: Option<AbortHandle>,
}

impl Setups {
    pub async fn status(&self, core: &Core, agent: AgentKind) -> Result<AgentStatus> {
        loop {
            let status = self.status_now(core, agent).await?;
            // The person can choose another folder while the program answers.
            let current = folder::current(core, agent)?;
            if status.folder == folder::text(core, &current.path) {
                return Ok(status);
            }
        }
    }

    async fn status_now(&self, core: &Core, agent: AgentKind) -> Result<AgentStatus> {
        let folder = folder::current(core, agent)?;
        let published = published(core, agent);
        let program = install::find(published).await;
        let is_outdated = program
            .as_ref()
            .is_some_and(|program| program.is_too_old(published));
        let account = match &program {
            Some(program) if !is_outdated => account(core, agent, program).await,
            _ => AgentAccount::None,
        };
        Ok(AgentStatus {
            version: program.as_ref().map(Program::version_text),
            is_outdated,
            update: program.and_then(|program| self.available_update(core, agent, &program)),
            folder: folder::text(core, &folder.path),
            account,
            setup: self.state(agent),
        })
    }

    /// Uses the session and the settings of another folder from the next message on.
    pub async fn choose_folder(&self, core: &Core, agent: AgentKind, path: &str) -> Result<()> {
        folder::choose(core, agent, path)?;
        // What was being done was for the other one.
        self.cancel(core, agent);
        self.show_status(core, agent).await;
        Ok(())
    }

    /// Does what is missing for the assistant to answer.
    pub fn activate(self: &Arc<Self>, core: &Arc<Core>, agent: AgentKind) {
        let (setups, shared) = (Arc::clone(self), Arc::clone(core));
        self.start(core, agent, AgentSetup::Activating, async move {
            let program = setups.program(&shared, agent).await?;
            match account(&shared, agent, &program).await {
                AgentAccount::None | AgentAccount::Expired => {
                    setups.sign_in(&shared, agent, &program).await
                }
                _ => Ok(()),
            }
        });
    }

    /// Signs in again, though there is a session: the person wants another account, or the
    /// service refuses the one the program has.
    pub fn change_account(self: &Arc<Self>, core: &Arc<Core>, agent: AgentKind) {
        let (setups, shared) = (Arc::clone(self), Arc::clone(core));
        self.start(core, agent, AgentSetup::Activating, async move {
            let program = setups.program(&shared, agent).await?;
            setups.sign_in(&shared, agent, &program).await
        });
    }

    /// Installs the last version of the program because the person asked for it.
    pub fn update(self: &Arc<Self>, core: &Arc<Core>, agent: AgentKind) {
        let (setups, shared) = (Arc::clone(self), Arc::clone(core));
        self.start(core, agent, AgentSetup::Updating, async move {
            setups.install_update(&shared, agent).await
        });
    }

    /// Looks for new versions while the app is open, and installs them when no chat is working.
    pub async fn keep_updated(self: Arc<Self>, core: Arc<Core>) {
        // When the app last updated each one by itself.
        let mut started: HashMap<AgentKind, Instant> = HashMap::new();
        loop {
            for agent in [AgentKind::Codex, AgentKind::Claude] {
                let is_waiting = started
                    .get(&agent)
                    .is_some_and(|started| started.elapsed() < UPDATE_RETRY);
                if self.is_update_due(&core, agent).await && !is_waiting && core.is_idle() {
                    started.insert(agent, Instant::now());
                    self.update_quietly(&core, agent);
                }
            }
            tokio::time::sleep(UPDATE_CHECK).await;
        }
    }

    /// Asks for the last version, shows it, and answers whether the app should install it.
    async fn is_update_due(&self, core: &Core, agent: AgentKind) -> bool {
        let published = published(core, agent);
        let release = match install::release(&core.http, published).await {
            Ok(release) => release,
            Err(error) => {
                tracing::info!(%error, ?agent, "Could not look for a new version");
                return false;
            }
        };
        let known = lock(&self.releases).insert(agent, release);
        let Some(program) = install::find(published).await else {
            return false;
        };
        let Some(update) = self.available_update(core, agent, &program) else {
            return false;
        };
        if known != Some(release) {
            self.show_status(core, agent).await;
        }
        // One that is too old can't answer: there is nothing to lose with the new one.
        update.is_automatic && (release.is_past_trial() || program.is_too_old(published))
    }

    fn available_update(
        &self,
        core: &Core,
        agent: AgentKind,
        program: &Program,
    ) -> Option<AgentUpdate> {
        let release = *lock(&self.releases).get(&agent)?;
        program.is_behind(&release).then(|| AgentUpdate {
            version: release.version_text(),
            is_automatic: program.is_from_installer(published(core, agent))
                && allows_updates(core, agent),
        })
    }

    /// Nobody asked for this update: if it fails, the version there was goes on.
    fn update_quietly(self: &Arc<Self>, core: &Arc<Core>, agent: AgentKind) {
        let (setups, shared) = (Arc::clone(self), Arc::clone(core));
        self.start(core, agent, AgentSetup::Updating, async move {
            if let Err(error) = setups.install_update(&shared, agent).await {
                tracing::warn!(%error, ?agent, "Could not update an assistant");
            }
            Ok(())
        });
    }

    async fn install_update(&self, core: &Core, agent: AgentKind) -> Result<()> {
        let program = install(published(core, agent)).await?;
        match self.available_update(core, agent, &program) {
            None => Ok(()),
            // The computer still runs another copy.
            Some(_) => Err(AppError::new(
                ErrorCode::AgentInstallFailed,
                format!(
                    "{} is still {}",
                    program.path.display(),
                    program.version_text()
                ),
            )),
        }
    }

    /// Works in the background. On one thing at a time for each assistant.
    fn start(
        self: &Arc<Self>,
        core: &Arc<Core>,
        agent: AgentKind,
        state: AgentSetup,
        work: impl Future<Output = Result<()>> + Send + 'static,
    ) {
        let mut setups = lock(&self.open);
        if setups.get(&agent).is_some_and(|setup| setup.task.is_some()) {
            return;
        }
        let (all, shared) = (Arc::clone(self), Arc::clone(core));
        // It can't end before it is in the list: that needs the lock.
        let task = tokio::spawn(async move {
            let result = work.await;
            all.finish(&shared, agent, result).await;
        });
        let setup = Setup {
            state,
            task: Some(task.abort_handle()),
        };
        setups.insert(agent, setup);
        drop(setups);
        self.announce(core, agent);
    }

    /// Stops what is being done, or forgets that it failed.
    pub fn cancel(&self, core: &Core, agent: AgentKind) {
        // The programs it runs end with the task.
        if let Some(Setup {
            task: Some(task), ..
        }) = lock(&self.open).remove(&agent)
        {
            task.abort();
        }
        self.announce(core, agent);
    }

    /// The assistant's program, installed or updated if it has to be.
    async fn program(&self, core: &Core, agent: AgentKind) -> Result<Program> {
        let published = published(core, agent);
        let step = match install::require(published).await {
            Ok(program) => return Ok(program),
            Err(error) if error.code == ErrorCode::AgentOutdated => AgentSetup::Updating,
            Err(_) => AgentSetup::Installing,
        };
        self.show(core, agent, step);
        let program = install(published).await?;
        self.show(core, agent, AgentSetup::Activating);
        Ok(program)
    }

    async fn sign_in(&self, core: &Core, agent: AgentKind, program: &Program) -> Result<()> {
        let on_page = |page: &str| {
            let state = AgentSetup::Authorizing {
                page: page.to_string(),
            };
            self.show(core, agent, state);
            if let Err(error) = core.host.open_url(page) {
                tracing::warn!(%error, "Could not open the sign-in of an assistant");
            }
        };
        within_step(ErrorCode::SignInTimedOut, async {
            match agent {
                AgentKind::Codex => codex_account::sign_in(core, program, on_page).await,
                AgentKind::Claude | AgentKind::ClaudeTerminal => {
                    let folder = &folder::current(core, agent)?;
                    Claude { program, folder }.sign_in(on_page).await
                }
            }
        })
        .await?;
        match account(core, agent, program).await {
            AgentAccount::None | AgentAccount::Expired => Err(AppError::new(
                ErrorCode::SignInFailed,
                "the program has no session after signing in",
            )),
            _ => Ok(()),
        }
    }

    async fn finish(&self, core: &Core, agent: AgentKind, result: Result<()>) {
        {
            let mut setups = lock(&self.open);
            match result {
                Ok(()) => setups.remove(&agent),
                Err(error) => {
                    tracing::warn!(%error, ?agent, "Could not activate an assistant");
                    let state = AgentSetup::Failed { error };
                    setups.insert(agent, Setup { state, task: None })
                }
            };
        }
        self.show_status(core, agent).await;
    }

    async fn show_status(&self, core: &Core, agent: AgentKind) {
        match self.status(core, agent).await {
            Ok(status) => core.host.emit(AppEvent::AgentChanged { agent, status }),
            Err(error) => tracing::error!(%error, ?agent, "Could not read an assistant"),
        }
    }

    fn show(&self, core: &Core, agent: AgentKind, state: AgentSetup) {
        if let Some(setup) = lock(&self.open).get_mut(&agent) {
            setup.state = state;
        }
        self.announce(core, agent);
    }

    fn state(&self, agent: AgentKind) -> Option<AgentSetup> {
        lock(&self.open)
            .get(&agent)
            .map(|setup| setup.state.clone())
    }

    fn announce(&self, core: &Core, agent: AgentKind) {
        let setup = self.state(agent);
        core.host.emit(AppEvent::AgentSetup { agent, setup });
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn published(core: &Core, agent: AgentKind) -> Published {
    match agent {
        AgentKind::Codex => CODEX,
        AgentKind::Claude | AgentKind::ClaudeTerminal => {
            // The installer reads it there.
            if claude::is_on_stable_channel(&folder::default(core, agent).path) {
                CLAUDE_STABLE
            } else {
                CLAUDE
            }
        }
    }
}

/// Whether the person left the program's own updates on. All the folders share the program: it
/// isn't updated if the default one or the current one say no.
fn allows_updates(core: &Core, agent: AgentKind) -> bool {
    let allows = |folder: &folder::Folder| match agent {
        AgentKind::Codex => codex_account::allows_updates(&folder.path),
        AgentKind::Claude | AgentKind::ClaudeTerminal => claude::allows_updates(&folder.path),
    };
    allows(&folder::default(core, agent))
        && folder::current(core, agent).is_ok_and(|folder| allows(&folder))
}

async fn install(published: Published) -> Result<Program> {
    within_step(ErrorCode::AgentInstallFailed, install::install(published)).await
}

/// A program that can't tell its account may still have one: the next message says what happens.
async fn account(core: &Core, agent: AgentKind, program: &Program) -> AgentAccount {
    let asked = async {
        match agent {
            AgentKind::Codex => codex_account::account(core, program).await,
            AgentKind::Claude | AgentKind::ClaudeTerminal => {
                let folder = &folder::current(core, agent)?;
                Claude { program, folder }.account().await
            }
        }
    };
    let answer = tokio::time::timeout(ACCOUNT_TIMEOUT, asked).await;
    let answer = answer.unwrap_or_else(|_| Err(AppError::internal("it took too long")));
    answer.unwrap_or_else(|error| {
        tracing::warn!(%error, ?agent, "An assistant could not tell its account");
        AgentAccount::SignedIn { email: None }
    })
}

/// Each step has its own time: a slow download takes none from the person's.
async fn within_step<T>(code: ErrorCode, step: impl Future<Output = Result<T>>) -> Result<T> {
    let result = tokio::time::timeout(STEP_TIMEOUT, step).await;
    result.unwrap_or_else(|_| Err(AppError::new(code, "it took too long")))
}
