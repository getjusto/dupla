//! The projects of the platforms: adding one from its link, connecting its program and keeping
//! it up to date. The specification is `docs/project-file.md`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::agents::process;
use crate::browser::AdminSignIn;
use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::mcp;
use crate::model::{
    InstallLink, McpServerPreview, OpenAccess, ProjectPreview, ProjectSetup, Workspace,
};
use crate::programs::{self, ProjectProgram};
use crate::project_file::{self, Cli, ProjectFile, Read};
use crate::store::{ProjectRecord, new_id, now_ms};
use crate::{files, http};

/// How often the app looks for changes in each project.
const REFRESH_AFTER_MS: i64 = 60 * 60 * 1000;
/// Often, because this Mac can sleep in between.
const REFRESH_CHECK: Duration = Duration::from_secs(5 * 60);
/// Several commands can fail in a row for the same reason.
const CHECK_AGAIN_MS: i64 = 30 * 1000;
/// The person may have to sign in to the platform first.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
const LOGOUT_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_LOGO_BYTES: usize = 5 * 1024 * 1024;
/// Side of the largest logo in the interface, at twice its size.
const LOGO_PIXELS: &str = "192";

#[derive(Debug, Default)]
pub struct Projects {
    /// What the app is doing to connect each project, and how to stop it.
    setups: Mutex<HashMap<String, Setup>>,
    /// When each one was last read, in this run of the app.
    read_at: Mutex<HashMap<String, i64>>,
    /// When the session of each one was last checked because its program failed.
    checked_at: Mutex<HashMap<String, i64>>,
    /// The codes of links that wait for the admin of their project to open.
    admin_codes: Mutex<HashMap<String, String>>,
}

#[derive(Debug)]
struct Setup {
    step: ProjectSetup,
    /// `None` once it failed.
    stop: Option<CancellationToken>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Projects {
    /// What the app is doing to connect a project.
    pub fn setup(&self, id: &str) -> Option<ProjectSetup> {
        lock(&self.setups).get(id).map(|setup| setup.step.clone())
    }

    /// Stops connecting a project, or forgets that it failed.
    pub fn cancel(&self, core: &Core, id: &str) {
        if let Some(setup) = lock(&self.setups).remove(id)
            && let Some(stop) = setup.stop
        {
            stop.cancel();
        }
        core.announce_workspace(id);
    }

    fn set(&self, core: &Core, id: &str, step: ProjectSetup) {
        if let Some(setup) = lock(&self.setups).get_mut(id) {
            setup.step = step;
        }
        core.announce_workspace(id);
    }
}

/// What a link proposes. Nothing of it runs yet.
pub async fn preview(core: &Core, link: &InstallLink) -> Result<ProjectPreview> {
    let url = http::trusted_url(&link.project)?;
    let known = core.store.project_by_url(url.as_str())?;
    let read = read_file(core, &url, None).await?;
    let ProjectFile {
        name,
        provider,
        cli,
        mcp,
        ..
    } = &read.file;
    Ok(ProjectPreview {
        workspace_id: known.map(|project| project.workspace_id),
        name: name.clone(),
        logo: logo(core, &read.file).await,
        provider: provider.name.clone(),
        host: host(&url),
        command: cli.as_ref().map(|cli| cli.command.clone()),
        package: cli.as_ref().map(|cli| cli.package.clone()),
        mcp_servers: mcp
            .iter()
            .map(|server| McpServerPreview {
                id: server.id.clone(),
                name: server.display_name().to_string(),
                host: host(&server.url),
                auth: server.auth,
            })
            .collect(),
    })
}

async fn read_file(core: &Core, url: &Url, etag: Option<&str>) -> Result<Read> {
    let read = project_file::read(&core.http, url, etag).await?;
    read.ok_or_else(|| AppError::new(ErrorCode::ProviderUnreachable, "nothing new, unasked"))
}

fn host(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    url.port()
        .map_or_else(|| host.to_string(), |port| format!("{host}:{port}"))
}

/// Adds the project of a link the person accepted, or returns to it, and starts connecting it.
pub async fn install(core: &Arc<Core>, link: &InstallLink) -> Result<Workspace> {
    let url = http::trusted_url(&link.project)?;
    let id = match core.store.project_by_url(url.as_str())? {
        Some(known) => {
            // The platform may have the page for its code since after the file was last read.
            // Without it, the person signs in to the admin by hand.
            if link.admin_code.is_some() && known.file.admin_sign_in.is_none() {
                let updated = async {
                    let Read { file, etag } = read_file(core, &url, None).await?;
                    update(core, &known, &file, etag).await
                };
                if let Err(error) = updated.await {
                    tracing::warn!(%error, "Could not read a project again");
                }
            }
            known.workspace_id
        }
        None => {
            let Read { file, etag } = read_file(core, &url, None).await?;
            let id = new_id();
            let folder = core.paths.workspace_folder(&id);
            files::prepare_workspace(&folder)?;
            let has_cli = file.cli.is_some();
            core.store
                .create_workspace(&id, &file.name, &folder.to_string_lossy())?;
            core.store.save_project(&ProjectRecord {
                workspace_id: id.clone(),
                url: url.to_string(),
                logo: logo(core, &file).await,
                file,
                etag,
                account: None,
                is_connected: !has_cli,
            })?;
            lock(&core.projects.read_at).insert(id.clone(), now_ms());
            id
        }
    };
    if let Some(code) = link.admin_code.clone() {
        lock(&core.projects.admin_codes).insert(id.clone(), code);
    }
    if core.store.project(&id)?.file.cli.is_some() {
        let code = link.code.clone();
        connect(core, &id, SignIn::Usual { code });
    }
    core.workspace(&id)
}

/// What to open instead of `url` when it is the admin of a project with a code that waits. It
/// answers once.
pub fn admin_sign_in(core: &Core, id: &str, url: &Url) -> Option<AdminSignIn> {
    let file = core.store.find_project(id).ok()??.file;
    let page = file.admin_sign_in?;
    if file.admin.as_ref() != Some(url) {
        return None;
    }
    let code = lock(&core.projects.admin_codes).remove(id)?;
    let given = json!({"code": code, "next": url});
    let script = format!(
        "if (location.href === {}) window.dupla = {given}",
        json!(page)
    );
    Some(AdminSignIn { page, script })
}

/// Who signs in.
#[derive(Debug, Clone)]
pub enum SignIn {
    /// Whoever has a session. Without one, a code signs in without the browser.
    Usual { code: Option<String> },
    /// Another account: the one there is signs out first.
    Another,
}

/// Does what is missing for a project to work: its program and its sign-in. How it goes is in
/// the workspace.
pub fn connect(core: &Arc<Core>, id: &str, sign_in: SignIn) {
    let stop = CancellationToken::new();
    let first = Setup {
        step: ProjectSetup::Preparing,
        stop: Some(stop.clone()),
    };
    // The last one wins: it can have a code that works.
    if let Some(previous) = lock(&core.projects.setups).insert(id.to_string(), first)
        && let Some(stop) = previous.stop
    {
        stop.cancel();
    }
    core.announce_workspace(id);
    let (core, id) = (Arc::clone(core), id.to_string());
    tokio::spawn(async move {
        let result = tokio::select! {
            result = try_connect(&core, &id, sign_in) => result,
            () = stop.cancelled() => return,
        };
        {
            let mut setups = lock(&core.projects.setups);
            // Another one started just now.
            if stop.is_cancelled() {
                return;
            }
            match result {
                Ok(()) => {
                    setups.remove(&id);
                }
                Err(error) => {
                    tracing::warn!(%error, "Could not connect a project");
                    let step = ProjectSetup::Failed { error };
                    setups.insert(id.clone(), Setup { step, stop: None });
                }
            }
        }
        core.announce_workspace(&id);
    });
}

async fn try_connect(core: &Core, id: &str, sign_in: SignIn) -> Result<()> {
    let show = |step| core.projects.set(core, id, step);
    let project = core.store.project(id)?;
    let Some(cli) = project.file.cli.as_ref() else {
        core.store.set_project_status(id, true, None)?;
        return Ok(());
    };
    if !programs::is_installed(core, cli) {
        // The app's own part, only the first time.
        programs::install_runtime(core).await?;
        show(ProjectSetup::Installing);
        programs::install(core, cli).await?;
    }
    show(ProjectSetup::Connecting);
    let terminal = Terminal::open(core, &project, cli)?;
    let code = match sign_in {
        SignIn::Usual { code } => {
            if let Ok(status) = terminal.status().await
                && status.logged_in
            {
                return save_status(core, id, status);
            }
            code
        }
        SignIn::Another => {
            if let Some(logout) = &cli.logout {
                let logout = process::run(terminal.command(logout));
                // Without an answer, the page of the platform still asks who signs in.
                let _ = tokio::time::timeout(LOGOUT_TIMEOUT, logout).await;
                core.store.set_project_status(id, false, None)?;
            }
            None
        }
    };
    let with_code = match (&cli.login_code, code) {
        (Some(variable), Some(code)) => {
            let mut command = terminal.command(&cli.login);
            command.env(variable, code);
            Some(command)
        }
        _ => None,
    };
    let signed_in = match with_code {
        Some(command) => Some(terminal.login(core, id, command).await),
        None => None,
    };
    // A code works once and for a while: the person can still approve it in their browser.
    if !matches!(signed_in, Some(Ok(()))) {
        if let Some(Err(error)) = signed_in {
            tracing::info!(%error, "The code of a link didn't work");
        }
        terminal
            .login(core, id, terminal.command(&cli.login))
            .await?;
    }
    show(ProjectSetup::Connecting);
    let status = terminal.status().await?;
    if !status.logged_in {
        return Err(AppError::new(
            ErrorCode::SignInFailed,
            "not signed in after it",
        ));
    }
    save_status(core, id, status)
}

fn save_status(core: &Core, id: &str, status: Status) -> Result<()> {
    core.store
        .set_project_status(id, status.logged_in, status.account.as_deref())
}

/// What `status` prints.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    logged_in: bool,
    account: Option<String>,
}

/// The program of a project, for the app itself.
struct Terminal<'a> {
    cli: &'a Cli,
    program: ProjectProgram,
    folder: PathBuf,
}

impl<'a> Terminal<'a> {
    fn open(core: &Core, project: &ProjectRecord, cli: &'a Cli) -> Result<Self> {
        let folder = PathBuf::from(core.store.workspace(&project.workspace_id)?.folder);
        let directory = core.paths.project_dir(&project.workspace_id)?;
        Ok(Self {
            program: programs::prepare(core, cli, &directory, &folder)?,
            cli,
            folder,
        })
    }

    fn command(&self, arguments: &[String]) -> tokio::process::Command {
        self.program.run(arguments, &self.folder)
    }

    async fn login(&self, core: &Core, id: &str, command: tokio::process::Command) -> Result<()> {
        let open = |page: &str| {
            let Ok(url) = http::trusted_url(page) else {
                return;
            };
            let page = url.to_string();
            if let Err(error) = core.host.open_url(&page) {
                tracing::warn!(%error, "Could not open the page of a sign-in");
            }
            core.projects
                .set(core, id, ProjectSetup::Authorizing { page });
        };
        let login = process::run_with_page(command, open);
        match tokio::time::timeout(LOGIN_TIMEOUT, login).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) => Err(AppError::new(ErrorCode::SignInFailed, error.detail)),
            Err(_) => Err(AppError::new(ErrorCode::SignInTimedOut, "login")),
        }
    }

    /// Fails when the program can't know it.
    async fn status(&self) -> Result<Status> {
        let status = process::run(self.command(&self.cli.status));
        let printed = tokio::time::timeout(COMMAND_TIMEOUT, status).await;
        let printed = printed.map_err(|_| AppError::new(ErrorCode::SignInTimedOut, "status"))??;
        printed
            .lines()
            .find_map(|line| serde_json::from_str(line.trim()).ok())
            .ok_or_else(|| AppError::new(ErrorCode::ProjectInvalid, "cli.status printed no status"))
    }
}

/// The program of a workspace for its assistants and terminals. `None` when it has no CLI or it
/// isn't installed yet.
pub fn program(core: &Core, workspace_id: &str) -> Result<Option<ProjectProgram>> {
    let Some(project) = core.store.find_project(workspace_id)? else {
        return Ok(None);
    };
    let Some(cli) = project.file.cli.as_ref() else {
        return Ok(None);
    };
    if !programs::is_installed(core, cli) {
        return Ok(None);
    }
    Ok(Some(Terminal::open(core, &project, cli)?.program))
}

/// Reads every project again while the app is open.
pub async fn keep_fresh(core: Arc<Core>) {
    let used: Vec<_> = core.store.projects().unwrap_or_default();
    programs::forget_unused(
        &core,
        &used
            .into_iter()
            .filter_map(|p| p.file.cli)
            .collect::<Vec<_>>(),
    );
    loop {
        for project in core.store.projects().unwrap_or_default() {
            refresh_if_old(&core, &project.workspace_id).await;
        }
        tokio::time::sleep(REFRESH_CHECK).await;
    }
}

async fn refresh_if_old(core: &Core, id: &str) {
    let is_recent = |at: &i64| now_ms() - at < REFRESH_AFTER_MS;
    let is_first = {
        let mut read_at = lock(&core.projects.read_at);
        if read_at.get(id).is_some_and(is_recent) || core.projects.setup(id).is_some() {
            return;
        }
        read_at.insert(id.to_string(), now_ms()).is_none()
    };
    if let Err(error) = refresh(core, id, is_first).await {
        tracing::warn!(%error, "Could not read a project again");
    }
}

/// Reads a project again: what changed in its file, and whether it is still connected. The first
/// time in this run of the app it reads the whole file, even if it is the same: an older version
/// didn't keep the fields it didn't know.
async fn refresh(core: &Core, id: &str, is_first: bool) -> Result<()> {
    let old = core.store.project(id)?;
    let etag = old.etag.as_deref().filter(|_| !is_first);
    let url = http::trusted_url(&old.url)?;
    // Without its address, the program can still say whether it is connected.
    let read = project_file::read(&core.http, &url, etag).await;
    if let Ok(Some(Read { file, etag })) = &read
        && let Err(error) = update(core, &old, file, etag.clone()).await
    {
        tracing::warn!(%error, "Could not apply the changes of a project");
    }
    // The person may have removed it meanwhile.
    let project = core.store.project(id)?;
    if let Some(cli) = project.file.cli.as_ref() {
        if programs::is_installed(core, cli)
            && let Ok(status) = Terminal::open(core, &project, cli)?.status().await
        {
            save_status(core, id, status)?;
        }
    } else if !project.is_connected {
        core.store.set_project_status(id, true, None)?;
    }
    core.announce_workspace(id);
    read.map(drop)
}

/// Looks at whether a project is still connected, after its program failed. Nothing waits for it.
pub fn check_later(core: &Arc<Core>, id: &str) {
    {
        let mut checked_at = lock(&core.projects.checked_at);
        let is_recent = |at: &i64| now_ms() - at < CHECK_AGAIN_MS;
        if checked_at.get(id).is_some_and(is_recent) || core.projects.setup(id).is_some() {
            return;
        }
        checked_at.insert(id.to_string(), now_ms());
    }
    let (core, id) = (Arc::clone(core), id.to_string());
    tokio::spawn(async move {
        let check = async {
            let project = core.store.project(&id)?;
            let Some(cli) = project.file.cli.as_ref() else {
                return Ok::<_, AppError>(());
            };
            let status = Terminal::open(&core, &project, cli)?.status().await?;
            if status.logged_in != project.is_connected {
                save_status(&core, &id, status)?;
                core.announce_workspace(&id);
            }
            Ok::<_, AppError>(())
        };
        // A program that can't know it changes nothing: it may only be without internet.
        if let Err(error) = check.await {
            tracing::info!(%error, "Could not see whether a project is connected");
        }
    });
}

async fn update(
    core: &Core,
    old: &ProjectRecord,
    file: &ProjectFile,
    etag: Option<String>,
) -> Result<()> {
    if file.cli != old.file.cli
        && let Some(cli) = &file.cli
    {
        // First, so the project always has a program that works.
        programs::install(core, cli).await?;
    }
    let logo = if file.logo == old.file.logo && old.logo.is_some() {
        old.logo.clone()
    } else {
        logo(core, file).await
    };
    let id = &old.workspace_id;
    if file.name != old.file.name {
        core.store.rename_workspace(id, &file.name)?;
    }
    if file.mcp != old.file.mcp {
        mcp::sync_project_servers(core, id, &old.file.mcp, &file.mcp);
    }
    let current = core.store.project(id)?;
    let is_connected = if file.cli.is_none() {
        true
    } else {
        current.is_connected
    };
    core.store.save_project(&ProjectRecord {
        file: file.clone(),
        etag,
        logo,
        is_connected,
        ..current
    })?;
    if file.cli.is_none() && !current.is_connected {
        core.store.set_project_status(id, true, None)?;
    }
    Ok(())
}

/// Ends the access of a project and forgets it. Answers the access that may still be open.
pub async fn remove(core: &Core, id: &str) -> Result<Option<OpenAccess>> {
    core.projects.cancel(core, id);
    let Some(project) = core.store.find_project(id)? else {
        return Ok(None);
    };
    let Some(cli) = project.file.cli.as_ref() else {
        return Ok(None);
    };
    let has_ended = match &cli.logout {
        _ if !project.is_connected => true,
        Some(logout) if programs::is_installed(core, cli) => {
            let logout = process::run(Terminal::open(core, &project, cli)?.command(logout));
            matches!(
                tokio::time::timeout(LOGOUT_TIMEOUT, logout).await,
                Ok(Ok(_))
            )
        }
        _ => false,
    };
    let provider = project.file.provider;
    Ok((!has_ended).then(|| OpenAccess {
        name: provider.name,
        url: provider.url.map(String::from),
    }))
}

/// The logo of a project as the interface shows it, without the internet. A project without one
/// that works uses its initial.
async fn logo(core: &Core, file: &ProjectFile) -> Option<String> {
    let url = file.logo.as_ref()?;
    match read_logo(core, url).await {
        Ok(logo) => Some(logo),
        Err(error) => {
            tracing::warn!(%error, "Could not read a logo");
            None
        }
    }
}

async fn read_logo(core: &Core, url: &Url) -> Result<String> {
    let response = http::get(&core.http, url)
        .send()
        .await
        .map_err(http::unreachable)?;
    let bytes = http::read_success(response, MAX_LOGO_BYTES).await?;
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    // Inside an image, its scripts and its links don't work.
    if start.contains("<svg") {
        return Ok(format!(
            "data:image/svg+xml;base64,{}",
            STANDARD.encode(bytes)
        ));
    }
    let folder = std::env::temp_dir().join(format!("dupla-{}", uuid::Uuid::new_v4()));
    files::create_private_dir(&folder)?;
    let small = shrink(&folder, &bytes).await;
    let _ = std::fs::remove_dir_all(&folder);
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(small?)))
}

/// `image` as a small PNG, with the tool of macOS.
async fn shrink(folder: &Path, image: &[u8]) -> Result<Vec<u8>> {
    let (large, small) = (folder.join("logo"), folder.join("logo.png"));
    std::fs::write(&large, image)?;
    let mut command = process::clean_command("/usr/bin/sips", "/usr/bin:/bin".as_ref());
    command.args(["-s", "format", "png", "-Z", LOGO_PIXELS]);
    command.arg(&large).arg("--out").arg(&small);
    process::run(command).await?;
    Ok(std::fs::read(&small)?)
}
