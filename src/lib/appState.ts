import {createContext, useCallback, useContext, useEffect, useMemo, useRef, useState} from 'react'
import {returnMessage} from '../chat/composers.ts'
import {copy} from '../copy.ts'
import type {
  AgentKind,
  AgentStatus,
  AppError,
  AppEvent,
  Chat,
  InstallLink,
  OpenAccess,
  Workspace,
} from '../types/index.ts'
import {app, onAppEvent, toAppError} from './app.ts'
import {type ChatRemoval, useChatRemoval} from './chatRemoval.ts'
import {applyToChats, forgetItems} from './chatStore.ts'
import {keepDraft, loadDrafts} from './drafts.ts'
import {applyToLiveness} from './liveness.ts'
import {type AgentStatuses, CHAT_AGENTS} from './models.ts'
import {notify} from './notices.ts'
import {applyToPanels, draftId, loadPanels, panel} from './panelStore.ts'
import {refreshResults} from './resultsStore.ts'

export interface AppState extends ChatRemoval {
  /** `null` while loading. */
  workspaces: Workspace[] | null
  workspace: Workspace | null
  /** Of the current workspace, the most recent first. */
  chats: Chat[]
  /** `null` is a new chat. */
  chat: Chat | null
  /** `null` until the first check ends. */
  agents: AgentStatuses | null
  /** Chats with an assistant waiting for the person, with their workspace. */
  waitingChats: ReadonlyMap<string, string>
  /** Chats that ended an answer the person hasn't seen, with their workspace. */
  unreadChats: ReadonlyMap<string, string>
  /** The ones the person keeps at hand, above the rest. */
  pinnedChats: ReadonlySet<string>
  pinChat: (id: string, isPinned: boolean) => void
  /** Leaves a chat to read it later, or as read. */
  markChat: (chat: Chat, isUnread: boolean) => void
  /** Answers the chat it shows. */
  selectWorkspace: (id: string) => Promise<string | null>
  selectChat: (id: string | null) => void
  updateWorkspace: (workspace: Workspace) => void
  forgetWorkspace: (id: string) => void
  updateChat: (chat: Chat) => void
  forgetChat: (id: string) => void
  refreshAgents: () => Promise<void>
  /** Why nothing could be read when the app opened. */
  startError: AppError | null
  startAgain: () => void
  /** An access whose end wasn't confirmed, to tell the person. */
  openAccess: OpenAccess | null
  setOpenAccess: (access: OpenAccess | null) => void
}

export const AppStateContext = createContext<AppState | null>(null)

export function useApp(): AppState {
  const state = useContext(AppStateContext)
  if (!state) throw new Error('useApp needs AppStateContext')
  return state
}

/** The current workspace, where the interface only exists with one. */
export function useWorkspace(): Workspace {
  const {workspace} = useApp()
  if (!workspace) throw new Error('There is no workspace')
  return workspace
}

/** The chat on the screen, also before its first message. `null` without a project. */
export function useShownChat(): string | null {
  const {chat, workspace} = useApp()
  return chat?.id ?? (workspace ? draftId(workspace.id) : null)
}

function withItem<T extends {id: string}>(items: T[], item: T): T[] {
  return items.some(({id}) => id === item.id)
    ? items.map(known => (known.id === item.id ? item : known))
    : [item, ...items]
}

const PINNED_PREFERENCE = 'pinnedChats'
const UNREAD_PREFERENCE = 'unreadChats'
const LAST_CHATS_PREFERENCE = 'lastChats'

function readPinned(stored: string | null): ReadonlySet<string> {
  try {
    const ids: unknown = JSON.parse(stored ?? '[]')
    return new Set(Array.isArray(ids) ? ids.filter(id => typeof id === 'string') : [])
  } catch {
    return new Set()
  }
}

/** The chats with their workspace, as they were kept. */
function readUnread(stored: string | null): [string, string][] {
  try {
    const chats: unknown = JSON.parse(stored ?? '[]')
    const isKnown = (chat: unknown): chat is [string, string] =>
      Array.isArray(chat) && chat.length === 2 && chat.every(part => typeof part === 'string')
    return Array.isArray(chats) ? chats.filter(isKnown) : []
  } catch {
    return []
  }
}

function readLastChats(stored: string | null): Map<string, string | null> {
  try {
    return new Map(JSON.parse(stored ?? '[]'))
  } catch {
    return new Map()
  }
}

function withChat(chats: ReadonlyMap<string, string>, id: string, workspaceId: string) {
  return chats.has(id) ? chats : new Map(chats).set(id, workspaceId)
}

function without(chats: ReadonlyMap<string, string>, id: string) {
  return chats.has(id) ? new Map([...chats].filter(([known]) => known !== id)) : chats
}

/** A page downloaded something. */
function tellDownload({chatId, name, path}: Extract<AppEvent, {type: 'downloaded'}>) {
  if (path === null) {
    notify({text: copy.browser.downloadFailed(name), isError: true})
    return
  }
  const run = () => panel.openFiles(chatId, path)
  notify({text: copy.browser.downloaded(name), action: {label: copy.files.show, run}})
}

export function useAppState(onLink: (link: InstallLink) => void): AppState {
  const [workspaces, setWorkspaces] = useState<Workspace[] | null>(null)
  const [workspaceId, setWorkspaceId] = useState<string | null>(null)
  const [chats, setChats] = useState<Chat[]>([])
  const [chatId, setChatId] = useState<string | null>(null)
  const [startError, setStartError] = useState<AppError | null>(null)
  /** Another one starts to read everything again. */
  const [attempt, setAttempt] = useState(0)
  const startAgain = useCallback(() => {
    setStartError(null)
    setAttempt(attempt => attempt + 1)
  }, [])
  /** The ones already checked. */
  const [statuses, setStatuses] = useState<Partial<Record<AgentKind, AgentStatus>>>({})
  const [openAccess, setOpenAccess] = useState<OpenAccess | null>(null)
  const [waitingChats, setWaitingChats] = useState<ReadonlyMap<string, string>>(new Map())
  const [unreadChats, setUnreadChats] = useState<ReadonlyMap<string, string>>(new Map())
  const [pinnedChats, setPinnedChats] = useState<ReadonlySet<string>>(new Set())
  /** The unread ones of the last time are already here. */
  const [hasUnread, setHasUnread] = useState(false)
  const working = useRef(new Set<string>())
  /** The one on the screen. */
  const shown = useRef<string | null>(null)
  shown.current = chatId
  const current = useRef<string | null>(null)
  current.current = workspaceId
  /** The one that was on the screen in each workspace. `null` is a new one. */
  const lastChats = useRef(new Map<string, string | null>())

  const selectChat = useCallback((id: string | null) => {
    setChatId(id)
    if (current.current) {
      lastChats.current.set(current.current, id)
      app.setPreference(LAST_CHATS_PREFERENCE, JSON.stringify([...lastChats.current]))
    }
    if (id) setUnreadChats(known => without(known, id))
  }, [])

  const selectWorkspace = useCallback(async (id: string) => {
    const [opened, chats] = await Promise.all([app.openWorkspace(id), app.chats(id)])
    setWorkspaces(known => withItem(known ?? [], opened))
    setWorkspaceId(id)
    // They can have been working, or waiting, since before this list was read.
    for (const {id, workspaceId, running, waitingFor} of chats) {
      if (running) working.current.add(id)
      if (waitingFor) setWaitingChats(known => withChat(known, id, workspaceId))
    }
    setChats(chats)
    // Where the person was in it.
    const last = lastChats.current.get(id)
    const shown = chats.some(chat => chat.id === last) ? (last ?? null) : null
    setChatId(shown)
    current.current = id
    return shown
  }, [])

  /** The person chose a notice. */
  const openChat = useCallback(
    async (workspaceId: string, chatId: string) => {
      if (current.current !== workspaceId) await selectWorkspace(workspaceId)
      selectChat(chatId)
    },
    [selectWorkspace, selectChat],
  )

  const pinChat = useCallback(
    (id: string, isPinned: boolean) => {
      const ids = [...pinnedChats].filter(known => known !== id)
      const next = isPinned ? [id, ...ids] : ids
      setPinnedChats(new Set(next))
      app.setPreference(PINNED_PREFERENCE, JSON.stringify(next))
    },
    [pinnedChats],
  )

  const markChat = useCallback(({id, workspaceId}: Chat, isUnread: boolean) => {
    setUnreadChats(known => (isUnread ? withChat(known, id, workspaceId) : without(known, id)))
  }, [])

  const updateWorkspace = useCallback((workspace: Workspace) => {
    setWorkspaces(known => withItem(known ?? [], workspace))
  }, [])

  /** It isn't in the list anymore, but it can come back. */
  const hideChat = useCallback((id: string) => {
    working.current.delete(id)
    setWaitingChats(known => without(known, id))
    setUnreadChats(known => without(known, id))
    setChats(known => known.filter(chat => chat.id !== id))
    setChatId(current => (current === id ? null : current))
  }, [])

  const updateChat = useCallback(
    (chat: Chat) => {
      const {id, workspaceId} = chat
      if (chat.deletedAt !== null) {
        hideChat(id)
        return
      }
      setWaitingChats(known =>
        chat.waitingFor ? withChat(known, id, workspaceId) : without(known, id),
      )
      if (chat.running) working.current.add(id)
      else if (working.current.delete(id) && (shown.current !== id || !document.hasFocus())) {
        setUnreadChats(known => withChat(known, id, workspaceId))
      }
      setChats(known => withItem(known, chat).toSorted((a, b) => b.updatedAt - a.updatedAt))
    },
    [hideChat],
  )

  const forgetWorkspace = useCallback((id: string) => {
    setWorkspaces(known => (known ?? []).filter(workspace => workspace.id !== id))
    const isOfAnother = ([, owner]: [string, string]) => owner !== id
    setWaitingChats(known => new Map([...known].filter(isOfAnother)))
    setUnreadChats(known => new Map([...known].filter(isOfAnother)))
    setWorkspaceId(null)
    setChats([])
    setChatId(null)
  }, [])

  const forgetChat = useCallback(
    (id: string) => {
      hideChat(id)
      forgetItems(id)
      panel.forget(id)
      keepDraft(id, '')
    },
    [hideChat],
  )

  const {removedChat, removeChat, undoRemoval} = useChatRemoval(
    useCallback(
      (chat: Chat) => {
        updateChat(chat)
        if (shown.current === null) selectChat(chat.id)
      },
      [updateChat, selectChat],
    ),
  )

  const refreshAgents = useCallback(async () => {
    const refresh = async (agent: AgentKind) => {
      const status = await app.agentStatus(agent)
      setStatuses(known => ({...known, [agent]: status}))
    }
    await Promise.all(CHAT_AGENTS.map(refresh))
  }, [])

  useEffect(() => {
    const stop = onAppEvent(event => {
      applyToChats(event)
      applyToPanels(event)
      applyToLiveness(event)
      if (event.type === 'downloaded') {
        const workspaceId = current.current
        if (workspaceId) refreshResults(workspaceId)
        // Who works in another chat doesn't have to know.
        const here = shown.current ?? (workspaceId && draftId(workspaceId))
        if (event.chatId === here) tellDownload(event)
      }
      if (event.type === 'messageReturned') returnMessage(event.chatId, event.text)
      if (event.type === 'workspaceChanged') updateWorkspace(event.workspace)
      if (event.type === 'chatChanged') updateChat(event.chat)
      if (event.type === 'installLink') onLink(event.link)
      if (event.type === 'openChat') openChat(event.workspaceId, event.chatId)
      if (event.type === 'agentChanged') {
        setStatuses(known => ({...known, [event.agent]: event.status}))
      }
      if (event.type === 'agentSetup') {
        const {agent, setup} = event
        setStatuses(known => {
          const status = known[agent]
          return status ? {...known, [agent]: {...status, setup}} : known
        })
      }
    })
    app.ready()
    return stop
  }, [updateWorkspace, updateChat, onLink, openChat])

  // Coming back to the app shows the chat that was open.
  useEffect(() => {
    const see = () => {
      const id = shown.current
      if (id) setUnreadChats(known => without(known, id))
    }
    window.addEventListener('focus', see)
    return () => window.removeEventListener('focus', see)
  }, [])

  // biome-ignore lint/correctness/useExhaustiveDependencies: another attempt reads it again
  useEffect(() => {
    const load = async () => {
      const [workspaces, stored] = await Promise.all([
        app.workspaces(),
        app.preference(LAST_CHATS_PREFERENCE),
        loadDrafts(),
        loadPanels(),
      ])
      lastChats.current = readLastChats(stored)
      const [last] = workspaces
      if (last) await selectWorkspace(last.id)
      setWorkspaces(workspaces)
    }
    load().catch(error => setStartError(toAppError(error)))
    app.preference(PINNED_PREFERENCE).then(stored => setPinnedChats(readPinned(stored)))
    app.preference(UNREAD_PREFERENCE).then(stored => {
      setUnreadChats(known => new Map([...readUnread(stored), ...known]))
      setHasUnread(true)
    })
    refreshAgents()
  }, [selectWorkspace, refreshAgents, attempt])

  useEffect(() => {
    if (hasUnread) app.setPreference(UNREAD_PREFERENCE, JSON.stringify([...unreadChats]))
  }, [hasUnread, unreadChats])

  const {codex, claude} = statuses
  const agents = useMemo(() => (codex && claude ? {codex, claude} : null), [codex, claude])

  // The first one read is the last one used. ⌘1 to ⌘9 need an order that doesn't change.
  const ordered = useMemo(
    () => workspaces?.toSorted((a, b) => a.name.localeCompare(b.name, 'es')) ?? null,
    [workspaces],
  )

  return useMemo(
    () => ({
      workspaces: ordered,
      workspace: workspaces?.find(({id}) => id === workspaceId) ?? null,
      // An event, or a message sent before changing workspace, can bring a chat of another one.
      chats: chats.filter(chat => chat.workspaceId === workspaceId),
      chat:
        chats.find(({id, workspaceId: owner}) => id === chatId && owner === workspaceId) ?? null,
      agents,
      waitingChats,
      unreadChats,
      pinnedChats,
      pinChat,
      markChat,
      selectWorkspace,
      selectChat,
      updateWorkspace,
      forgetWorkspace,
      updateChat,
      forgetChat,
      removedChat,
      removeChat,
      undoRemoval,
      refreshAgents,
      openAccess,
      setOpenAccess,
      startError,
      startAgain,
    }),
    [
      workspaces,
      ordered,
      workspaceId,
      chats,
      chatId,
      agents,
      waitingChats,
      unreadChats,
      pinnedChats,
      pinChat,
      markChat,
      openAccess,
      startError,
      startAgain,
      selectWorkspace,
      selectChat,
      updateWorkspace,
      forgetWorkspace,
      updateChat,
      forgetChat,
      removedChat,
      removeChat,
      undoRemoval,
      refreshAgents,
    ],
  )
}
