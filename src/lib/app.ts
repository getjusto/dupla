/** The operations of the app, as `src-tauri/src/commands.rs` defines them. */
import {invoke} from '@tauri-apps/api/core'
import {listen} from '@tauri-apps/api/event'
import type {
  AgentFolder,
  AgentKind,
  AgentModel,
  AgentStatus,
  AppError,
  AppEvent,
  ApprovalDecision,
  AppVersion,
  BrowserTab,
  Chat,
  ChatItem,
  ChatMatch,
  FileVersion,
  InstallLink,
  LocalProjectInput,
  McpServer,
  McpServerInput,
  ModelChoice,
  NewSheet,
  OpenAccess,
  ProjectPreview,
  Sheet,
  TerminalOutput,
  Viewport,
  Workspace,
  WorkspaceFile,
} from '../types/index.ts'

export interface Bounds {
  x: number
  y: number
  width: number
  height: number
}

/** What the Edit menu of the Mac does with the text where the cursor is. */
export type Edit = 'cut' | 'copy' | 'paste' | 'selectAll'

/** Headers only take ASCII. */
function base64(text: string): string {
  return btoa(String.fromCharCode(...new TextEncoder().encode(text)))
}

let lastPlacement: Promise<unknown> = Promise.resolve()

/** Showing and hiding a page run one after the other: they can't swap. */
function placement(name: string, args?: Record<string, unknown>): Promise<void> {
  const command = lastPlacement.then(() => invoke<void>(name, args))
  lastPlacement = command.catch(() => {})
  return command
}

export const app = {
  ready: () => invoke<void>('ready'),
  /** Puts the window away. The assistants go on. */
  closeWindow: () => invoke<void>('close_window'),

  appVersion: () => invoke<AppVersion>('app_version'),
  checkAppUpdate: () => invoke<void>('check_app_update'),
  /** Changes to the version that is ready. Asks first if an assistant is working. */
  restartToUpdate: () => invoke<void>('restart_to_update'),

  workspaces: () => invoke<Workspace[]>('workspaces'),
  openWorkspace: (id: string) => invoke<Workspace>('open_workspace', {id}),
  createLocalProject: (input: LocalProjectInput) =>
    invoke<Workspace>('create_local_project', {input}),
  updateLocalProject: (id: string, input: LocalProjectInput) =>
    invoke<Workspace>('update_local_project', {id, input}),
  /** Answers the access that may still be open at its platform. */
  removeWorkspace: (id: string) => invoke<OpenAccess | null>('remove_workspace', {id}),

  saveMcpServer: (workspaceId: string, input: McpServerInput) =>
    invoke<McpServer>('save_mcp_server', {workspaceId, input}),
  removeMcpServer: (workspaceId: string, serverId: string) =>
    invoke<void>('remove_mcp_server', {workspaceId, serverId}),
  connectMcpServer: (workspaceId: string, serverId: string) =>
    invoke<void>('connect_mcp_server', {workspaceId, serverId}),
  disconnectMcpServer: (workspaceId: string, serverId: string) =>
    invoke<void>('disconnect_mcp_server', {workspaceId, serverId}),
  cancelMcpSetup: (workspaceId: string, serverId: string) =>
    invoke<void>('cancel_mcp_setup', {workspaceId, serverId}),

  /** A link that someone pasted. */
  readLink: (link: string) => invoke<InstallLink>('read_link', {link}),
  /** What a link proposes. Nothing of it runs until `installProject`. */
  previewProject: (link: InstallLink) => invoke<ProjectPreview>('preview_project', {link}),
  /** These start in the background: the `setup` of the project tells how it goes. */
  installProject: (link: InstallLink) => invoke<Workspace>('install_project', {link}),
  connectProject: (id: string) => invoke<void>('connect_project', {id}),
  /** Signs in again, with the account the person chooses. */
  changeProjectAccount: (id: string) => invoke<void>('change_project_account', {id}),
  /** Also forgets that it failed. */
  cancelProjectSetup: (id: string) => invoke<void>('cancel_project_setup', {id}),

  agentStatus: (agent: AgentKind) => invoke<AgentStatus>('agent_status', {agent}),
  agentModels: (agent: AgentKind) => invoke<AgentModel[]>('agent_models', {agent}),
  /** Where the assistant's program can have a session, the default one first. */
  agentFolders: (agent: AgentKind) => invoke<AgentFolder[]>('agent_folders', {agent}),
  /** Ends after `agentChanged` tells whether the assistant can answer with it. */
  chooseAgentFolder: (agent: AgentKind, path: string) =>
    invoke<void>('choose_agent_folder', {agent, path}),
  /** These start in the background: `agentSetup` and `agentChanged` tell how they go. */
  activateAgent: (agent: AgentKind) => invoke<void>('activate_agent', {agent}),
  updateAgent: (agent: AgentKind) => invoke<void>('update_agent', {agent}),
  changeAgentAccount: (agent: AgentKind) => invoke<void>('change_agent_account', {agent}),
  /** Also forgets that it failed. */
  cancelAgentSetup: (agent: AgentKind) => invoke<void>('cancel_agent_setup', {agent}),

  chats: (workspaceId: string) => invoke<Chat[]>('chats', {workspaceId}),
  /** Chats where the words were written. */
  searchChats: (workspaceId: string, search: string) =>
    invoke<ChatMatch[]>('search_chats', {workspaceId, search}),
  createChat: (workspaceId: string, choice: ModelChoice) =>
    invoke<Chat>('create_chat', {workspaceId, choice}),
  /** Who answers from the next message on. */
  chooseModel: (id: string, choice: ModelChoice) => invoke<Chat>('choose_model', {id, choice}),
  renameChat: (id: string, title: string) => invoke<Chat>('rename_chat', {id, title}),
  /** It can come back for a month. */
  deleteChat: (id: string) => invoke<void>('delete_chat', {id}),
  deletedChats: (workspaceId: string) => invoke<Chat[]>('deleted_chats', {workspaceId}),
  restoreChat: (id: string) => invoke<Chat>('restore_chat', {id}),
  /** For good. */
  eraseChat: (id: string) => invoke<void>('erase_chat', {id}),
  chatItems: (chatId: string) => invoke<ChatItem[]>('chat_items', {chatId}),
  /**
   * While the assistant works, it reads the message without stopping. `attachments` are the files
   * the text names.
   */
  sendMessage: (chatId: string, text: string, attachments: string[]) =>
    invoke<void>('send_message', {chatId, text, attachments}),
  /** Asks for the end of the last answer. `attachments` are the ones of the message it answers. */
  resumeTurn: (chatId: string, attachments: string[]) =>
    invoke<void>('resume_turn', {chatId, attachments}),
  stopTurn: (chatId: string) => invoke<void>('stop_turn', {chatId}),
  decide: (itemId: string, decision: ApprovalDecision) =>
    invoke<void>('decide', {itemId, decision}),
  /** Sends what the assistant proposed to tell the makers of the app. */
  sendFeedback: (itemId: string) => invoke<void>('send_feedback', {itemId}),
  declineFeedback: (itemId: string) => invoke<void>('decline_feedback', {itemId}),
  /** The answers to a question by the id of each one, or `null` to close it. */
  answer: (itemId: string, answers: Record<string, string[]> | null) =>
    invoke<void>('answer', {itemId, answers}),

  /** Opens the terminal of a chat or returns to it. Answers what it wrote so far. */
  openTerminal: (chatId: string, columns: number, rows: number) =>
    invoke<TerminalOutput>('open_terminal', {chatId, columns, rows}),
  writeTerminal: (id: string, text: string) => invoke<void>('write_terminal', {id, text}),
  resizeTerminal: (id: string, columns: number, rows: number) =>
    invoke<void>('resize_terminal', {id, columns, rows}),

  /** An empty file or folder for something attached, in the folder `inside`. Answers its path. */
  createAttachment: (workspaceId: string, inside: string | null, name: string, isFolder: boolean) =>
    invoke<string>('create_attachment', {workspaceId, inside, name, isFolder}),
  writeAttachment: (workspaceId: string, path: string, bytes: ArrayBuffer) =>
    invoke<void>('write_attachment', bytes, {
      headers: {workspace: base64(workspaceId), path: base64(path)},
    }),
  /** Once it is complete. Answers its path from now on. */
  finishAttachment: (workspaceId: string, path: string) =>
    invoke<string>('finish_attachment', {workspaceId, path}),

  /** What the assistant has made for the person. */
  files: (workspaceId: string) => invoke<WorkspaceFile[]>('files', {workspaceId}),
  readFile: (workspaceId: string, path: string) =>
    invoke<ArrayBuffer>('read_file', {workspaceId, path}),
  /** What a document looks like, up to `size` points on each side. Fails if nothing can draw it. */
  thumbnail: (workspaceId: string, path: string, size: number) =>
    invoke<ArrayBuffer>('thumbnail', {workspaceId, path, size}),
  openFile: (workspaceId: string, path: string) => invoke<void>('open_file', {workspaceId, path}),
  /** These only change what the assistant made, in the folders of `out`. */
  createFolder: (workspaceId: string, inside: string, name: string) =>
    invoke<string>('create_folder', {workspaceId, inside, name}),
  /** Answers their paths there. */
  moveFiles: (workspaceId: string, paths: string[], inside: string) =>
    invoke<string[]>('move_files', {workspaceId, paths, inside}),
  /** Copies there files that the person sent. Answers the new paths. */
  keepFiles: (workspaceId: string, paths: string[], inside: string) =>
    invoke<string[]>('keep_files', {workspaceId, paths, inside}),
  /** Answers its new path. */
  renameFile: (workspaceId: string, path: string, name: string) =>
    invoke<string>('rename_file', {workspaceId, path, name}),
  /** Puts them in the Trash. Answers the id to undo it. */
  deleteFiles: (workspaceId: string, paths: string[]) =>
    invoke<string>('delete_files', {workspaceId, paths}),
  /** Brings back files that an assistant deleted. Answers their paths. */
  recoverFiles: (workspaceId: string, paths: string[]) =>
    invoke<string[]>('recover_files', {workspaceId, paths}),
  undoDeletion: (id: string) => invoke<void>('undo_deletion', {id}),
  /** A part of a long file. Empty when it ended. */
  readPart: (
    workspaceId: string,
    path: string,
    version: string | null,
    start: number,
    length: number,
  ) => invoke<ArrayBuffer>('read_part', {workspaceId, path, version, start, length}),
  /** What a workbook of Excel has, sheet by sheet. */
  readSheets: (workspaceId: string, path: string, version: string | null) =>
    invoke<Sheet[]>('read_sheets', {workspaceId, path, version}),
  /** A document of Word as HTML. */
  readDocument: (workspaceId: string, path: string, version: string | null) =>
    invoke<string>('read_document', {workspaceId, path, version}),
  /** Opens the panel of the Mac to print `html`, a page complete by itself. */
  printPage: (html: string) => invoke<void>('print_page', {html}),
  /** Leaves it in the files as a PDF. Answers its path. */
  savePdf: (workspaceId: string, name: string, html: string) =>
    invoke<string>('save_pdf', {workspaceId, name, html}),
  /** Leaves a workbook of Excel in the files. Answers its path. */
  saveWorkbook: (workspaceId: string, name: string, sheets: NewSheet[]) =>
    invoke<string>('save_workbook', {workspaceId, name, sheets}),
  /** How it was before each change, the last one first. Only the ones the app saw. */
  fileVersions: (workspaceId: string, path: string) =>
    invoke<FileVersion[]>('file_versions', {workspaceId, path}),
  readVersion: (workspaceId: string, path: string, id: string) =>
    invoke<ArrayBuffer>('read_version', {workspaceId, path, id}),
  /** Leaves it as it was. Answers the version it had, to go back to it. */
  restoreVersion: (workspaceId: string, path: string, id: string) =>
    invoke<string>('restore_version', {workspaceId, path, id}),
  /** Copies them to the downloads of the Mac. Answers the names they have there. */
  downloadFiles: (workspaceId: string, paths: string[]) =>
    invoke<string[]>('download_files', {workspaceId, paths}),
  revealDownload: (name: string) => invoke<void>('reveal_download', {name}),
  /** Leaves them in the clipboard, to paste them in another app. */
  copyFiles: (workspaceId: string, paths: string[]) =>
    invoke<void>('copy_files', {workspaceId, paths}),
  /** Opens the list of the Mac with where to send them, next to the pointer. */
  shareFiles: (workspaceId: string, paths: string[]) =>
    invoke<void>('share_files', {workspaceId, paths}),
  /** The person starts to drag files or folders. Ends when they let them go. */
  dragFiles: (workspaceId: string, paths: string[]) =>
    invoke<void>('drag_files', {workspaceId, paths}),
  /** Shows a file in Finder, or what is in a folder. */
  revealFile: (workspaceId: string, path: string) =>
    invoke<void>('reveal_file', {workspaceId, path}),
  /** Saves a copy of a file where the person chooses. */
  saveCopy: (workspaceId: string, path: string) => invoke<void>('save_copy', {workspaceId, path}),
  /** `tabId` is for a page of the browser. Without it, it is what the person does here. */
  edit: (edit: Edit, tabId: string | null = null) => invoke<void>('edit', {edit, tabId}),
  /** Other ways to write a word of `text`. None if it is right. */
  corrections: (text: string, start: number, length: number) =>
    invoke<string[]>('corrections', {text, start, length}),
  openWeb: (url: string) => invoke<void>('open_web', {url}),
  instructions: (workspaceId: string) => invoke<string>('instructions', {workspaceId}),
  setInstructions: (workspaceId: string, text: string) =>
    invoke<void>('set_instructions', {workspaceId, text}),

  preference: (name: string) => invoke<string | null>('preference', {name}),
  setPreference: (name: string, value: string) => invoke<void>('set_preference', {name, value}),

  browserTabs: (chatId: string) => invoke<BrowserTab[]>('browser_tabs', {chatId}),
  /** Opens a tab with an address or a search, or empty. What starts with `?` is a search. */
  openTab: (chatId: string, address: string | null) =>
    invoke<BrowserTab>('open_tab', {chatId, address}),
  navigateTab: (id: string, address: string) => invoke<void>('navigate_tab', {id, address}),
  moveTab: (id: string, movement: 'back' | 'forward' | 'reload' | 'stop') =>
    invoke<void>('move_tab', {id, movement}),
  closeTab: (id: string) => invoke<void>('close_tab', {id}),
  /** The person looks at this tab: the assistant uses it by default. */
  selectTab: (id: string) => invoke<void>('select_tab', {id}),
  printTab: (id: string) => invoke<void>('print_tab', {id}),
  /** Makes a page look bigger or smaller. */
  zoomTab: (id: string, step: 'in' | 'out' | 'reset') => invoke<void>('zoom_tab', {id, step}),
  /** Goes to the next place with `text`, or to the one before. Answers whether there is one. */
  findInTab: (id: string, text: string, isBackwards: boolean) =>
    invoke<boolean>('find_in_tab', {id, text, isBackwards}),
  resizeTab: (id: string, viewport: Viewport) => invoke<void>('resize_tab', {id, viewport}),
  answerPageDialog: (id: string, accept: boolean, text: string | null) =>
    invoke<void>('answer_page_dialog', {id, accept, text}),
  /** The tabs of a chat that wasn't created yet become the ones of `to`. */
  adoptTabs: (from: string, to: string) => invoke<void>('adopt_tabs', {from, to}),
  /** What a page shows now, as JPEG. */
  photographTab: (id: string, maxWidth: number) =>
    invoke<ArrayBuffer>('photograph_tab', {id, maxWidth}),
  /** Shows a page over this space of the interface. */
  placeTab: (id: string, bounds: Bounds) => placement('place_tab', {id, bounds}),
  hideBrowser: () => placement('hide_browser'),
}

/** Calls `handler` with every event of the app. Answers how to stop. */
export function onAppEvent(handler: (event: AppEvent) => void): () => void {
  const listening = listen<AppEvent>('app-event', ({payload}) => handler(payload))
  return () => {
    listening.then(stop => stop())
  }
}

/** The error of a failed operation. */
export function toAppError(error: unknown): AppError {
  if (typeof error === 'object' && error && 'code' in error && 'detail' in error) {
    return error as AppError
  }
  return {code: 'internal', detail: String(error)}
}
