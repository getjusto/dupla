//! Running a message through an assistant and keeping what it answers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use url::Url;

use crate::agents::{
    AgentEvent, Answer, Inbox, Input, Message, Outcome, Request, Turn, claude, codex,
    codex_account, folder, install,
};
use crate::core::{Core, NoticeKind};
use crate::error::{AppError, ErrorCode, Result};
use crate::gateway::{APP_SERVER, Gateway};
use crate::instructions::Runtime;
use crate::mcp;
use crate::model::{
    Activity, ActivityStatus, AgentKind, AppEvent, Approval, ApprovalDecision, ApprovalKind,
    ApprovalStatus, ChatItem, ItemContent, Question, QuestionStatus, StoredError, Workspace,
};
use crate::programs::ProjectProgram;
use crate::projects;
use crate::store::{ChatRecord, ConversationRecord, Store, now_ms};
use crate::versions::{self, Snapshot, Versions};
use crate::{app_tools, files, instructions, markdown, text};

const MAX_TITLE_CHARS: usize = 60;
const MAX_NOTICE_CHARS: usize = 180;
/// Of the conversation another assistant had, the end is what matters.
const MAX_EARLIER_CHARS: usize = 60_000;
const END_CHECK: Duration = Duration::from_millis(50);
/// What a command could write in a file after the last thing that is known of an answer.
const LAST_WORK_MS: i64 = 10 * 60 * 1000;
/// How much of a text can be lost if the app ends while it is being written.
const TEXT_SAVE_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Debug, Default)]
pub struct Turns {
    /// Chats with an assistant working, and how to reach it: `None` while what it did is being
    /// saved, when it doesn't hear anything anymore.
    running: Mutex<HashMap<String, Option<mpsc::UnboundedSender<Input>>>>,
    /// What waits for the person, by the item that shows it.
    waiting: Mutex<HashMap<String, Waiting>>,
}

/// A request of an assistant that the person hasn't answered.
#[derive(Debug, Clone)]
struct Waiting {
    chat_id: String,
    /// The assistant's own name for the request.
    key: String,
    /// The tool of the app it asks for.
    tool: Option<String>,
    outlives_turn: bool,
}

/// What makes an assistant work.
#[derive(Debug, Clone, Copy)]
pub enum Start<'a> {
    /// The person wrote something.
    Message {
        text: &'a str,
        /// Paths of the files the text names, relative to the workspace folder.
        attachments: &'a [String],
    },
    /// The person wants the end of the last answer, which was cut. The attachments are the ones
    /// of its message.
    Resume { attachments: &'a [String] },
}

/// Everything a turn needs, checked before the message is saved.
enum Engine {
    Codex {
        program: install::Program,
        connection: codex_account::Connection,
        /// Each project has its own.
        home: PathBuf,
    },
    Claude {
        program: install::Program,
        folder: folder::Folder,
    },
}

/// Before the assistant changes them, and once it did. It reads the disk: apart from the rest.
async fn keep_versions(versions: &Versions) -> Snapshot {
    let versions = versions.clone();
    let kept = tokio::task::spawn_blocking(move || versions.keep_all()).await;
    kept.unwrap_or_else(|error| {
        tracing::warn!(%error, "Could not keep the versions of the files");
        Snapshot::new()
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Turns {
    pub fn is_running(&self, chat_id: &str) -> bool {
        lock(&self.running).contains_key(chat_id)
    }

    /// Waits for the assistant of a chat to end.
    pub async fn wait(&self, chat_id: &str) {
        while self.is_running(chat_id) {
            tokio::time::sleep(END_CHECK).await;
        }
    }

    pub fn stop(&self, chat_id: &str) {
        if let Some(Some(turn)) = lock(&self.running).get(chat_id) {
            // Kept if nobody reads yet: the assistant may still be starting.
            let _ = turn.send(Input::Stop);
        }
    }

    /// Asks every assistant to stop, and waits for them to save what they did.
    pub async fn stop_all(&self) {
        let chats: Vec<String> = lock(&self.running).keys().cloned().collect();
        for chat in &chats {
            self.stop(chat);
        }
        for chat in &chats {
            self.wait(chat).await;
        }
    }

    pub fn count(&self) -> usize {
        lock(&self.running).len()
    }

    /// Starts the assistant, or gives it the message if it is already working. What it does
    /// arrives as events.
    pub async fn start(
        self: &Arc<Self>,
        core: &Arc<Core>,
        gateway: &Arc<Gateway>,
        chat_id: &str,
        start: Start<'_>,
    ) -> Result<()> {
        let chat = core.store.chat(chat_id)?;
        let workspace = core.store.workspace(&chat.workspace_id)?;
        let receiver = loop {
            {
                let mut running = lock(&self.running);
                match running.get(chat_id) {
                    Some(Some(turn)) => {
                        let Start::Message { text, attachments } = start else {
                            return Err(AppError::new(ErrorCode::TurnInProgress, chat_id));
                        };
                        // Under the lock: a turn only ends after reading what it was sent.
                        let message = save_message(core, &chat, &workspace, text, attachments)?;
                        let _ = turn.send(Input::Message(message));
                        return Ok(());
                    }
                    // What the last one did goes before this in the chat.
                    Some(None) => {}
                    None => {
                        let (sender, receiver) = mpsc::unbounded_channel();
                        running.insert(chat_id.to_string(), Some(sender));
                        break receiver;
                    }
                }
            }
            tokio::time::sleep(END_CHECK).await;
        };
        // Whatever happens from here, the chat stops being «running».
        let running = Running {
            turns: Arc::clone(self),
            core: Arc::clone(core),
            chat_id: chat_id.to_string(),
        };
        let engine = Engine::prepare(core, &chat).await?;
        let access = gateway.open(&chat.id, &workspace.id);
        let chat_dir = core.paths.chat_dir(&chat.id)?;
        files::prepare_workspace(Path::new(&workspace.folder))?;
        let project = core.store.find_project(&workspace.id)?;
        let program = projects::program(core, &workspace.id)?;
        let mcp_servers = mcp::prepare_for_turn(core, &workspace.id).await?;
        let mcp_names: HashMap<String, String> = mcp_servers
            .iter()
            .map(|server| (server.id.clone(), server.name.clone()))
            .collect();
        let runtime = Runtime {
            harness: engine.harness(),
            model: chat.choice.model.as_deref(),
            effort: chat.choice.effort.as_deref(),
        };
        let instructions = instructions::prepare(
            &workspace,
            project.as_ref(),
            program.as_ref(),
            &mcp_servers,
            &chat_dir,
            runtime,
        )?;
        let native_id = engine.conversation(&chat);
        let items = core.store.items(&chat.id)?;
        self.dismiss_questions(core, chat_id)?;
        let (mut message, earlier) = match start {
            Start::Message { text, attachments } => {
                let message = save_message(core, &chat, &workspace, text, attachments)?;
                (message, items.as_slice())
            }
            Start::Resume { attachments } => {
                let (before, last) = last_turn(&items);
                core.store.touch_chat(&chat.id)?;
                core.add_item(&chat.id, ItemContent::TurnResumed)?;
                let message = |text| Message {
                    text,
                    attachments: attached(&workspace, attachments),
                    items: Vec::new(),
                };
                if last.iter().any(is_answer) {
                    (
                        message(text::CONTINUE_MESSAGE.to_string()),
                        items.as_slice(),
                    )
                } else {
                    (message(asked(last)), before)
                }
            }
        };
        if native_id.is_none()
            && let Some(earlier) = earlier_conversation(earlier)
        {
            message.text = format!("{earlier}\n\n{}", message.text);
        }
        let mut turn = Turn {
            message,
            model: chat.choice.model.clone(),
            effort: chat.choice.effort.clone(),
            native_id,
            instructions,
            folder: PathBuf::from(&workspace.folder),
            chat_dir,
            data: core.paths.data().to_path_buf(),
            access,
            program,
            mcp_servers,
        };
        let site = workspace.site_url.clone();
        core.set_running(chat_id, true);
        let versions = core.versions(&workspace.id)?;

        let provider = provider_of(&core.store, &workspace.id)?;
        let connection = engine.connection();
        let (turns, core) = (Arc::clone(self), Arc::clone(core));
        tokio::spawn(async move {
            let started = Instant::now();
            let before = keep_versions(&versions).await;
            let started_at = now_ms();
            let mut inbox = Inbox::new(receiver);
            let mut was_stopped = false;
            let unread = loop {
                let mut history = History {
                    turns: &turns,
                    core: &core,
                    chat: &chat,
                    connection: &connection,
                    program: turn.program.as_ref(),
                    mcp_names: &mcp_names,
                    provider: &provider,
                    site: site.as_deref(),
                    open: HashMap::new(),
                    is_retrying: false,
                    renews_at: None,
                };
                let result = engine
                    .run(&turn, &mut inbox, &mut |event| {
                        history.record(event);
                    })
                    .await;
                history.close();
                let renews_at = history.renews_at;
                match result {
                    Ok(Outcome::Finished) => {}
                    Ok(Outcome::Stopped) => was_stopped = true,
                    Err(error) => {
                        tracing::warn!(%error, "A turn failed");
                        let mut error = StoredError::from(error);
                        error.renews_at = renews_at;
                        record(&core, &chat.id, ItemContent::Error { error });
                        was_stopped = true;
                    }
                }
                // Under the lock, so no message is left without a reader.
                let mut open_turns = lock(&turns.running);
                let unread = inbox.unread();
                if was_stopped || unread.is_empty() {
                    open_turns.insert(chat.id.clone(), None);
                    break unread;
                }
                // It couldn't take them while working: it goes on with them.
                if let Some(message) = Message::join(unread) {
                    turn.message = message;
                }
                let current = core.store.chat(&chat.id).ok();
                turn.native_id = current.and_then(|chat| chat.native_id);
            };
            // Claude Code also gives back the one it was working on.
            for message in unread {
                if message
                    .items
                    .iter()
                    .any(|id| turn.message.items.contains(id))
                {
                    continue;
                }
                return_message(&core, &chat.id, message);
            }
            let milliseconds = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
            let after = keep_versions(&versions).await;
            let files = versions::changed(&before, &after);
            // It reads the files that look the same: apart from the rest too.
            let compared = tokio::task::spawn_blocking(move || versions.removed(&before, &after));
            let mut removed = compared.await.unwrap_or_default();
            removed.retain(|path| !core.is_own_removal(&chat.workspace_id, path, started_at));
            let done = ItemContent::TurnDone {
                milliseconds,
                was_stopped,
                was_interrupted: false,
                removed,
                files,
            };
            record(&core, &chat.id, done);
            tell_end(&core, &chat.id);
            // The access of this turn ends before the chat accepts another message.
            drop(turn);
            drop(running);
        });
        Ok(())
    }

    /// The person's answer to an action the assistant asked about.
    pub fn decide(
        &self,
        core: &Core,
        gateway: &Gateway,
        item_id: &str,
        decision: ApprovalDecision,
    ) -> Result<()> {
        let waiting = self.take_waiting(item_id)?;
        if decision == ApprovalDecision::ApproveInSession
            && let Some(tool) = &waiting.tool
        {
            gateway.allow(&waiting.chat_id, tool);
        }
        self.answer_turn(&waiting, Answer::Approval(decision));
        let mut item = core.store.item(item_id)?;
        if let ItemContent::Approval(approval) = &mut item.content {
            approval.status = match decision {
                ApprovalDecision::Decline => ApprovalStatus::Declined,
                ApprovalDecision::Approve | ApprovalDecision::ApproveInSession => {
                    ApprovalStatus::Approved
                }
            };
        }
        core.save_item(&item)?;
        core.announce_chat(&waiting.chat_id);
        Ok(())
    }

    /// The person's answers to a question, or `None` when they closed it. Answers the message
    /// to send when the assistant that asked isn't working anymore.
    pub fn answer(
        &self,
        core: &Core,
        item_id: &str,
        answers: Option<HashMap<String, Vec<String>>>,
    ) -> Result<Option<String>> {
        let waiting = self.take_waiting(item_id)?;
        let mut item = core.store.item(item_id)?;
        if let ItemContent::Question(question) = &mut item.content {
            question.status = match &answers {
                Some(answers) => {
                    question.answers.clone_from(answers);
                    QuestionStatus::Answered
                }
                None => QuestionStatus::Dismissed,
            };
        }
        core.save_item(&item)?;
        core.announce_chat(&waiting.chat_id);
        let late = answers.as_ref().map(crate::agents::answers_text);
        if self.answer_turn(&waiting, Answer::Question(answers)) {
            Ok(None)
        } else {
            Ok(late)
        }
    }

    fn take_waiting(&self, item_id: &str) -> Result<Waiting> {
        lock(&self.waiting)
            .remove(item_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "nobody waits for it anymore"))
    }

    /// Whether there was a turn to give the answer to.
    fn answer_turn(&self, waiting: &Waiting, answer: Answer) -> bool {
        let key = waiting.key.clone();
        lock(&self.running)
            .get(&waiting.chat_id)
            .and_then(Option::as_ref)
            .is_some_and(|turn| turn.send(Input::Answer { key, answer }).is_ok())
    }

    /// Closes the questions of a finished turn: the person wrote something else.
    fn dismiss_questions(&self, core: &Core, chat_id: &str) -> Result<()> {
        let left: Vec<String> = lock(&self.waiting)
            .iter()
            .filter(|(_, waiting)| waiting.chat_id == chat_id)
            .map(|(item_id, _)| item_id.clone())
            .collect();
        for item_id in left {
            self.answer(core, &item_id, None)?;
        }
        Ok(())
    }

    /// Forgets what waits in a chat that no longer exists.
    pub fn forget(&self, chat_id: &str) {
        lock(&self.waiting).retain(|_, waiting| waiting.chat_id != chat_id);
    }
}

/// Takes a message that the assistant never read out of the chat, for the person to send it when
/// they want.
fn return_message(core: &Core, chat_id: &str, message: Message) {
    let Message { text, items, .. } = message;
    for item_id in items {
        if let Err(error) = core.store.delete_item(&item_id) {
            tracing::error!(%error, "Could not take a message out of a chat");
            return;
        }
        core.host.emit(AppEvent::MessageReturned {
            chat_id: chat_id.to_string(),
            item_id,
            text: text.clone(),
        });
    }
}

/// Ends the answers that were cut when the app closed.
pub fn close_interrupted(core: &Core) -> Result<()> {
    for chat in core.store.interrupted_chats()? {
        let items = core.store.items(&chat.id)?;
        let (_, last) = last_turn(&items);
        // What it did after it was asked to go on, if it was.
        let start = last
            .iter()
            .rposition(|item| matches!(item.content, ItemContent::TurnResumed));
        let last = &last[start.unwrap_or(0)..];
        let (Some(first), Some(end)) = (last.first(), last.last()) else {
            continue;
        };
        let folder = core.store.workspace(&chat.workspace_id)?.folder;
        let done = ItemContent::TurnDone {
            milliseconds: end.created_at - first.created_at,
            was_stopped: true,
            was_interrupted: true,
            removed: Vec::new(),
            files: files::results_between(
                Path::new(&folder),
                first.created_at,
                end.created_at + LAST_WORK_MS,
            ),
        };
        core.add_item(&chat.id, done)?;
    }
    Ok(())
}

/// Tells the person how the last answer of a chat ended, if it wasn't them who stopped it.
fn tell_end(core: &Core, chat_id: &str) {
    let items = core.store.items(chat_id).unwrap_or_default();
    let is_waiting = core
        .store
        .chat(chat_id)
        .map(|chat| chat.waiting_for.is_some());
    let [.., last, done] = items.as_slice() else {
        return;
    };
    match (&last.content, &done.content) {
        (ItemContent::Error { .. }, _) => core.notify(chat_id, NoticeKind::Failed),
        // It already told that it waits.
        _ if is_waiting.unwrap_or(true) => {}
        (
            _,
            ItemContent::TurnDone {
                was_stopped: false, ..
            },
        ) => {
            let answer = items.iter().rev().find_map(|item| match &item.content {
                ItemContent::Assistant { text } => Some(text.as_str()),
                _ => None,
            });
            let start = markdown::beginning(answer.unwrap_or_default(), MAX_NOTICE_CHARS);
            core.notify(chat_id, NoticeKind::Answered(start));
        }
        _ => {}
    }
}

fn record(core: &Core, chat_id: &str, content: ItemContent) {
    if let Err(error) = core.add_item(chat_id, content) {
        tracing::error!(%error, "Could not record something in a chat");
    }
}

struct Running {
    turns: Arc<Turns>,
    core: Arc<Core>,
    chat_id: String,
}

impl Drop for Running {
    fn drop(&mut self) {
        lock(&self.turns.running).remove(&self.chat_id);
        self.core.set_running(&self.chat_id, false);
    }
}

impl Engine {
    async fn prepare(core: &Core, chat: &ChatRecord) -> Result<Self> {
        match chat.choice.agent {
            AgentKind::Codex => {
                let home = core.paths.project_dir(&chat.workspace_id)?.codex_home()?;
                Ok(Self::Codex {
                    program: install::require(install::CODEX).await?,
                    connection: codex_account::connection(core, &home)?,
                    home,
                })
            }
            AgentKind::Claude => Ok(Self::Claude {
                program: install::require(install::CLAUDE).await?,
                folder: folder::current(core, chat.choice.agent)?,
            }),
            AgentKind::ClaudeTerminal => Err(AppError::internal("this chat is a terminal")),
        }
    }

    fn harness(&self) -> &'static str {
        match self {
            Self::Codex { .. } => "Codex",
            Self::Claude { .. } => "Claude Code",
        }
    }

    /// What a conversation needs to go on: the same provider in Codex, and in Claude Code the
    /// folder that has its history.
    fn connection(&self) -> String {
        match self {
            Self::Codex { connection, .. } => connection.provider().to_string(),
            Self::Claude { folder, .. } => folder.path.to_string_lossy().into_owned(),
        }
    }

    /// The conversation of the chat, if the assistant can go on with it.
    fn conversation(&self, chat: &ChatRecord) -> Option<String> {
        let id = chat.native_id.as_ref()?;
        let is_known = match self {
            Self::Codex { .. } => chat.native_connection == Some(self.connection()),
            // One that was stopped at once has an id but was never written.
            Self::Claude { folder, .. } => claude::has_conversation(&folder.path, id),
        };
        is_known.then(|| id.clone())
    }

    async fn run(
        &self,
        turn: &Turn,
        inbox: &mut Inbox,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<Outcome> {
        match self {
            Self::Codex {
                program,
                connection,
                home,
            } => {
                let codex = codex::Codex {
                    program,
                    home,
                    connection,
                };
                codex.run(turn, inbox, on_event).await
            }
            Self::Claude { program, folder } => {
                let claude = claude::Claude { program, folder };
                claude.run(turn, inbox, on_event).await
            }
        }
    }
}

/// Deletes the conversations of deleted chats from the assistants' own history. One that can't
/// be deleted now stays in the list.
pub async fn forget_conversations(core: &Core) -> Result<()> {
    static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _running = RUNNING.lock().await;
    for conversation in core.store.conversations_to_forget()? {
        match forget_conversation(core, &conversation).await {
            Ok(()) => core.store.conversation_forgotten(&conversation.native_id)?,
            Err(error) => tracing::warn!(%error, "Could not delete a conversation yet"),
        }
    }
    Ok(())
}

async fn forget_conversation(core: &Core, conversation: &ConversationRecord) -> Result<()> {
    let ConversationRecord {
        agent,
        native_id,
        native_connection,
        workspace_id,
    } = conversation;
    match agent {
        // Its history went away with the project.
        AgentKind::Codex if core.store.workspace(workspace_id).is_err() => Ok(()),
        AgentKind::Codex => {
            let codex = codex::Codex {
                program: &install::require(install::CODEX).await?,
                home: &core.paths.project_dir(workspace_id)?.codex_home()?,
                connection: &codex_account::Connection::none(),
            };
            codex.delete_conversation(native_id).await
        }
        AgentKind::Claude => {
            let folder = folder::of_conversation(core, *agent, native_connection.as_deref());
            claude::delete_conversation(&folder.path, native_id)
        }
        // In the person's own history.
        AgentKind::ClaudeTerminal => Ok(()),
    }
}

/// The real paths of the files a message names. One that isn't there anymore stays only as a
/// name.
fn attached(workspace: &Workspace, paths: &[String]) -> Vec<PathBuf> {
    let folder = Path::new(&workspace.folder);
    let files = paths.iter();
    files
        .filter_map(|path| files::resolve_inside(folder, path).ok())
        .collect()
}

/// Shows what the person wrote in the chat, and answers it as the assistant reads it.
fn save_message(
    core: &Core,
    chat: &ChatRecord,
    workspace: &Workspace,
    text: &str,
    attachments: &[String],
) -> Result<Message> {
    let text = text.trim().to_string();
    if chat.title == text::NEW_CHAT_TITLE {
        core.store.rename_chat(&chat.id, &title(&text))?;
    }
    core.store.touch_chat(&chat.id)?;
    let item = core.add_item(&chat.id, ItemContent::User { text: text.clone() })?;
    Ok(Message {
        attachments: attached(workspace, attachments),
        text,
        items: vec![item.id],
    })
}

/// The items of a chat before its last turn, and the ones of it.
fn last_turn(items: &[ChatItem]) -> (&[ChatItem], &[ChatItem]) {
    let mut start = 0;
    let mut has_ended = true;
    for (index, item) in items.iter().enumerate() {
        match item.content {
            ItemContent::User { .. } if has_ended => {
                start = index;
                has_ended = false;
            }
            ItemContent::TurnDone { .. } => has_ended = true,
            _ => {}
        }
    }
    items.split_at(start)
}

/// Whether the assistant did or said something there.
fn is_answer(item: &ChatItem) -> bool {
    match &item.content {
        ItemContent::Assistant { text } => !text.trim().is_empty(),
        ItemContent::Activity { .. } | ItemContent::View { .. } | ItemContent::Question(_) => true,
        _ => false,
    }
}

/// What the person asked in a turn.
fn asked(items: &[ChatItem]) -> String {
    let messages = items.iter().filter_map(|item| match &item.content {
        ItemContent::User { text } => Some(text.as_str()),
        _ => None,
    });
    messages.collect::<Vec<_>>().join("\n\n")
}

/// What was said in the chat before this assistant came to it. `None` in a new chat.
fn earlier_conversation(items: &[ChatItem]) -> Option<String> {
    let lines: Vec<String> = items
        .iter()
        .filter_map(|item| match &item.content {
            ItemContent::User { text } => Some(format!("Person: {text}")),
            ItemContent::Assistant { text } => Some(format!("Assistant: {text}")),
            ItemContent::Activity {
                activity:
                    Activity::Program {
                        command,
                        only_reads: false,
                        ..
                    },
                status: ActivityStatus::Completed,
                ..
            } => Some(format!("[done: {command}]")),
            _ => None,
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    let text = lines.join("\n\n");
    let start = text
        .char_indices()
        .rev()
        .nth(MAX_EARLIER_CHARS)
        .map_or(0, |(start, _)| start);
    let cut = if start == 0 { "" } else { "…" };
    Some(format!(
        "<earlier_conversation>\n{}\n\n{cut}{}\n</earlier_conversation>",
        text::EARLIER_CONVERSATION_NOTE,
        &text[start..]
    ))
}

/// The start of the first message names the chat.
fn title(message: &str) -> String {
    let message = markdown::without_links(message);
    let first_line = message
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(text::NEW_CHAT_TITLE);
    match first_line.char_indices().nth(MAX_TITLE_CHARS) {
        Some((end, _)) => {
            let cut = &first_line[..end];
            let words = cut.rsplit_once(' ').map_or(cut, |(words, _)| words);
            format!("{}…", words.trim_end_matches([',', '.', ':', ';']))
        }
        None => first_line.to_string(),
    }
}

fn is_program(item: &ChatItem) -> bool {
    matches!(
        &item.content,
        ItemContent::Activity {
            activity: Activity::Program { .. },
            ..
        }
    )
}

/// Whether an item is a command that changed something at the platform.
fn changes_project(item: &ChatItem) -> bool {
    matches!(
        &item.content,
        ItemContent::Activity {
            activity: Activity::Program {
                only_reads: false,
                ..
            },
            ..
        }
    )
}

/// Turns what the assistant reports into items of the chat.
struct History<'a> {
    turns: &'a Turns,
    core: &'a Arc<Core>,
    chat: &'a ChatRecord,
    /// By [`Engine::connection`].
    connection: &'a str,
    /// The program of the project, its MCP servers, the platform and the project's site.
    program: Option<&'a ProjectProgram>,
    mcp_names: &'a HashMap<String, String>,
    provider: &'a str,
    site: Option<&'a str>,
    /// Texts and activities still open, by the assistant's key.
    open: HashMap<String, Open>,
    is_retrying: bool,
    renews_at: Option<i64>,
}

/// An item that will still change.
struct Open {
    item: ChatItem,
    saved_at: Instant,
}

impl From<ChatItem> for Open {
    fn from(item: ChatItem) -> Self {
        let saved_at = Instant::now();
        Self { item, saved_at }
    }
}

/// The platform of a workspace's project, by its name.
fn provider_of(store: &Store, workspace_id: &str) -> Result<String> {
    let project = store.find_project(workspace_id)?;
    Ok(project.map_or_else(String::new, |project| project.file.provider.name))
}

impl History<'_> {
    fn record(&mut self, event: AgentEvent) {
        if let Err(error) = self.try_record(event) {
            tracing::error!(%error, "Could not record what the assistant did");
        }
    }

    fn try_record(&mut self, event: AgentEvent) -> Result<()> {
        self.set_retrying(matches!(event, AgentEvent::Retrying));
        match event {
            AgentEvent::Retrying => Ok(()),
            AgentEvent::LimitRenews { at } => {
                self.renews_at = Some(at);
                Ok(())
            }
            AgentEvent::Started { id } => {
                let store = &self.core.store;
                store.set_chat_conversation(&self.chat.id, &id, self.connection)
            }
            AgentEvent::TextDelta { key, text } => {
                self.write(key, text, |text| ItemContent::Assistant { text })
            }
            AgentEvent::ReasoningDelta { key, text } => {
                self.write(key, text, |text| ItemContent::Reasoning { text })
            }
            AgentEvent::TextDone { key, text } => {
                self.finish_text(&key, ItemContent::Assistant { text })
            }
            AgentEvent::ReasoningDone { key, text } => {
                // Its maker may only show it while it thinks, or never.
                if text.trim().is_empty() {
                    let written = self.open.remove(&key);
                    return written.map_or(Ok(()), |open| self.core.save_item(&open.item));
                }
                self.finish_text(&key, ItemContent::Reasoning { text })
            }
            AgentEvent::ActivityStarted { key, activity } => {
                let content = ItemContent::Activity {
                    activity: self.recognize(activity),
                    status: ActivityStatus::Running,
                    output: None,
                };
                let item = self.core.add_item(&self.chat.id, content)?;
                self.open.insert(key, item.into());
                Ok(())
            }
            AgentEvent::ActivityDone { key, end, output } => match self.open.remove(&key) {
                Some(Open { item, .. }) => {
                    if end == ActivityStatus::Completed && changes_project(&item) {
                        self.reload_site();
                    }
                    // Its session may have ended.
                    if end == ActivityStatus::Failed && is_program(&item) {
                        projects::check_later(self.core, &self.chat.workspace_id);
                    }
                    self.close_item(item, end, output)
                }
                // A tool of the app, which records it.
                None => Ok(()),
            },
            // The gateway or MCP server never saw the call.
            AgentEvent::ToolDenied {
                server,
                tool,
                arguments,
                reason,
            } => {
                let activity = if server == APP_SERVER {
                    app_tools::activity(&tool, &arguments)
                } else {
                    Activity::Mcp {
                        server: self.mcp_names.get(&server).cloned().unwrap_or(server),
                        tool,
                    }
                };
                let content = ItemContent::Activity {
                    activity,
                    status: ActivityStatus::Denied,
                    output: reason,
                };
                self.core.add_item(&self.chat.id, content).map(drop)
            }
            AgentEvent::Asked {
                key,
                request,
                outlives_turn,
            } => self.ask(key, request, outlives_turn),
            AgentEvent::Withdrawn { key } => {
                let left: Vec<String> = lock(&self.turns.waiting)
                    .iter()
                    .filter(|(_, waiting)| waiting.chat_id == self.chat.id && waiting.key == key)
                    .map(|(item_id, _)| item_id.clone())
                    .collect();
                left.iter().try_for_each(|item_id| self.expire(item_id))
            }
        }
    }

    /// Tells whether the assistant is trying to reach its maker again.
    fn set_retrying(&mut self, is_retrying: bool) {
        if self.is_retrying != is_retrying {
            self.is_retrying = is_retrying;
            self.core.host.emit(AppEvent::Retrying {
                chat_id: self.chat.id.clone(),
                is_retrying,
            });
        }
    }

    /// Adds to a text that is being written.
    fn write(
        &mut self,
        key: String,
        text: String,
        content: impl Fn(String) -> ItemContent,
    ) -> Result<()> {
        let Open { item, saved_at } = match self.open.get_mut(&key) {
            Some(open) => open,
            None => {
                let item = self.core.add_item(&self.chat.id, content(String::new()))?;
                self.open.entry(key).or_insert(item.into())
            }
        };
        if let ItemContent::Assistant { text: written } | ItemContent::Reasoning { text: written } =
            &mut item.content
        {
            written.push_str(&text);
        }
        // The interface already has it: only for the next start, if this one ends here.
        if saved_at.elapsed() >= TEXT_SAVE_INTERVAL {
            self.core.store.save_item(item)?;
            *saved_at = Instant::now();
        }
        self.core.host.emit(AppEvent::Delta {
            chat_id: self.chat.id.clone(),
            item_id: item.id.clone(),
            text,
        });
        Ok(())
    }

    fn finish_text(&mut self, key: &str, content: ItemContent) -> Result<()> {
        match self.open.remove(key) {
            Some(Open { item, .. }) => self.core.save_item(&ChatItem { content, ..item }),
            None => self.core.add_item(&self.chat.id, content).map(drop),
        }
    }

    /// Tells the program of the project from any other command, and names project MCP servers.
    fn recognize(&self, activity: Activity) -> Activity {
        match activity {
            Activity::Command { command } => {
                if let Some(program) = self.program
                    && let Some(only_reads) = program.recognize(&command)
                {
                    return Activity::Program {
                        provider: self.provider.to_string(),
                        command,
                        only_reads,
                    };
                }
                Activity::Command { command }
            }
            Activity::Mcp { server, tool } => Activity::Mcp {
                server: self.mcp_names.get(&server).cloned().unwrap_or(server),
                tool,
            },
            other => other,
        }
    }

    /// Something changed at the platform: the site beside the chat may be old.
    fn reload_site(&self) {
        let origin = |url: &str| Url::parse(url).ok().map(|url| url.origin());
        let Some(site) = self.site.and_then(origin) else {
            return;
        };
        let browser = self.core.host.browser();
        for tab in browser.tabs(&self.chat.id) {
            if tab.url.as_deref().and_then(origin).as_ref() == Some(&site) {
                browser.reload(&tab.id);
            }
        }
    }

    /// Shows what the assistant asks and remembers how to answer it.
    fn ask(&self, key: String, request: Request, outlives_turn: bool) -> Result<()> {
        let mut allowed = None;
        let notice = match &request {
            Request::Question(questions) => {
                let first = questions.first().map(|asked| asked.question.as_str());
                let question = markdown::beginning(first.unwrap_or_default(), MAX_NOTICE_CHARS);
                NoticeKind::Question(question)
            }
            Request::Approval(_) | Request::Tool { .. } => NoticeKind::Approval,
        };
        let content = match request {
            Request::Approval(approval) => ItemContent::Approval(approval),
            Request::Question(questions) => ItemContent::Question(Question {
                questions,
                answers: HashMap::new(),
                status: QuestionStatus::Waiting,
            }),
            Request::Tool {
                server,
                tool,
                arguments,
                reason,
            } => {
                allowed = (server == APP_SERVER).then(|| tool.clone());
                let detail = if server == APP_SERVER {
                    tool
                } else {
                    let name = self
                        .mcp_names
                        .get(&server)
                        .map_or(server.as_str(), String::as_str);
                    format!("{name}: {tool}")
                };
                ItemContent::Approval(Approval {
                    kind: ApprovalKind::Tool,
                    detail,
                    arguments: Some(arguments),
                    reason,
                    can_allow_in_session: true,
                    status: ApprovalStatus::Waiting,
                })
            }
        };
        let item = self.core.add_item(&self.chat.id, content)?;
        lock(&self.turns.waiting).insert(
            item.id,
            Waiting {
                chat_id: self.chat.id.clone(),
                key,
                tool: allowed,
                outlives_turn,
            },
        );
        self.core.announce_chat(&self.chat.id);
        self.core.notify(&self.chat.id, notice);
        Ok(())
    }

    /// Closes a request nobody waits for.
    fn expire(&self, item_id: &str) -> Result<()> {
        lock(&self.turns.waiting).remove(item_id);
        let mut item = self.core.store.item(item_id)?;
        match &mut item.content {
            ItemContent::Approval(approval) => approval.status = ApprovalStatus::Expired,
            ItemContent::Question(question) => question.status = QuestionStatus::Expired,
            _ => {}
        }
        self.core.save_item(&item)?;
        self.core.announce_chat(&self.chat.id);
        Ok(())
    }

    fn close_item(
        &self,
        mut item: ChatItem,
        end: ActivityStatus,
        text: Option<String>,
    ) -> Result<()> {
        if let ItemContent::Activity { status, output, .. } = &mut item.content {
            *status = end;
            *output = text;
        }
        self.core.save_item(&item)
    }

    /// Keeps what was written when the turn ended, and closes what it was waiting for.
    fn close(&mut self) {
        self.set_retrying(false);
        for Open { item, .. } in std::mem::take(&mut self.open).into_values() {
            if let Err(error) = self.close_item(item, ActivityStatus::Failed, None) {
                tracing::error!(%error, "Could not close an item");
            }
        }
        let left: Vec<String> = lock(&self.turns.waiting)
            .iter()
            .filter(|(_, waiting)| waiting.chat_id == self.chat.id && !waiting.outlives_turn)
            .map(|(item_id, _)| item_id.clone())
            .collect();
        for item_id in left {
            if let Err(error) = self.expire(&item_id) {
                tracing::error!(%error, "Could not close a request");
            }
        }
    }
}
