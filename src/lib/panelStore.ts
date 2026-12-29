/**
 * What is open at the right of each chat: the tabs of its browser, what the assistant showed and
 * the files. Kept for every chat, so coming back to one finds it as it was.
 */
import {useSyncExternalStore} from 'react'
import type {AppEvent, BrowserTab, ChatItem, View} from '../types/index.ts'
import {app} from './app.ts'
import {RESULTS} from './references.ts'

/** Something that isn't a page, in a tab of its own. */
export interface OpenView {
  id: string
  view: Exclude<View, {kind: 'website'}>
}

/** A page that loads when the person looks at it, like the ones of the last time. */
export interface SleepingPage {
  id: string
  url: string
  title: string
}

export interface PanelState {
  isOpen: boolean
  /** It takes the place of the chat. */
  isWide: boolean
  pages: BrowserTab[]
  sleeping: SleepingPage[]
  views: OpenView[]
  /** The folder or the file that the files show. */
  place: string
  /** What they showed before that, to go on from there. */
  cameFrom: string | null
  /** Id of a page or a view, `FILES`, or `null` for the list of what can be opened. */
  active: string | null
}

export const FILES = 'files'

const EMPTY: PanelState = {
  isOpen: true,
  isWide: false,
  pages: [],
  sleeping: [],
  views: [],
  place: RESULTS,
  cameFrom: null,
  active: null,
}

const panels = new Map<string, PanelState>()
/** Workspaces whose pages were already opened beside their next chat. */
export const shownPages = new Set<string>()
const listeners = new Set<() => void>()

const DRAFT = 'workspace:'
const FILE = 'file:'
const SLEEPING = 'sleeping:'

/** The tabs of the chat that a workspace hasn't started yet. The app knows it by this name. */
export function draftId(workspaceId: string): string {
  return `${DRAFT}${workspaceId}`
}

function fileView(path: string): OpenView {
  const title = path.split('/').at(-1) ?? path
  return {id: `${FILE}${path}`, view: {kind: 'file', title, path}}
}

function change(chatId: string, change: (panel: PanelState) => Partial<PanelState>) {
  const panel = panels.get(chatId) ?? EMPTY
  panels.set(chatId, {...panel, ...change(panel)})
  for (const listener of listeners) listener()
  remember(chatId)
}

// What was open the last time.

const PREFERENCE = 'panels'
const SAVE_MS = 800
/** The ones of the chats used last. */
const MAX_REMEMBERED = 60

/** How a panel is kept: without what its chat already has. */
interface Remembered {
  isOpen: boolean
  isWide: boolean
  place: string
  pages: {url: string; title: string}[]
  /** Ids of items of the chat, or `file:` and a path. */
  views: string[]
  /** Address of a page, id of a view, `FILES` or `null`. */
  active: string | null
}

let remembered = new Map<string, Remembered>()
/** The ones that are already as they were. */
const restored = new Set<string>()
let timer: ReturnType<typeof setTimeout> | undefined

function remember(chatId: string) {
  const panel = panels.get(chatId)
  if (chatId.startsWith(DRAFT)) return
  // The assistant opened something before the person came: what there was is still to come back.
  if (panel && remembered.has(chatId) && !restored.has(chatId)) return
  remembered.delete(chatId)
  if (panel) {
    const pages = [
      ...panel.pages.flatMap(({id, url, title}) => (url ? {id, url, title: title ?? ''} : [])),
      ...panel.sleeping,
    ]
    // The last ones go at the end.
    remembered.set(chatId, {
      isOpen: panel.isOpen,
      isWide: panel.isWide,
      place: panel.place,
      pages: pages.map(({url, title}) => ({url, title})),
      views: panel.views.map(({id}) => id),
      active: pages.find(({id}) => id === panel.active)?.url ?? panel.active,
    })
  }
  clearTimeout(timer)
  timer = setTimeout(() => {
    remembered = new Map([...remembered].slice(-MAX_REMEMBERED))
    app.setPreference(PREFERENCE, JSON.stringify([...remembered]))
  }, SAVE_MS)
}

/** Reads how the panels were. Before any chat is on the screen. */
export async function loadPanels() {
  try {
    remembered = new Map(JSON.parse((await app.preference(PREFERENCE)) ?? '[]'))
  } catch (error) {
    console.error('Could not read what was open', error)
  }
}

/** Leaves the panel of a chat as it was the last time. Once: then it is as the person leaves it. */
export function restorePanel(chatId: string, items: readonly ChatItem[]) {
  if (restored.has(chatId)) return
  restored.add(chatId)
  const before = remembered.get(chatId)
  if (!before) return
  const views = before.views.flatMap((id): OpenView[] => {
    if (id.startsWith(FILE)) return [fileView(id.slice(FILE.length))]
    const content = items.find(item => item.id === id)?.content
    return content?.type === 'view' && content.view.kind !== 'website'
      ? [{id, view: content.view}]
      : []
  })
  change(chatId, panel => {
    // The assistant may have opened something before the person came.
    const sleeping = before.pages
      .filter(({url}) => !panel.pages.some(page => page.url === url))
      .map(({url, title}, index) => ({id: `${SLEEPING}${index}`, url, title}))
    const active = sleeping.find(({url}) => url === before.active)?.id ?? before.active
    const isThere = [FILES, null, ...views.map(({id}) => id), ...sleeping.map(({id}) => id)]
    return {
      isOpen: before.isOpen,
      isWide: before.isWide,
      place: before.place,
      sleeping,
      views: [...views, ...panel.views.filter(({id}) => !before.views.includes(id))],
      active: panel.active ?? (isThere.includes(active) ? active : null),
    }
  })
}

/** The ids of the tabs, in the order they are shown. The files aren't one: they are always there. */
export function tabIds({pages, sleeping, views}: PanelState): string[] {
  return [...pages, ...sleeping, ...views].map(({id}) => id)
}

export function applyToPanels(event: AppEvent) {
  if (event.type === 'browserTabs') {
    change(event.chatId, panel => {
      // The assistant can open one that was sleeping.
      const sleeping = panel.sleeping.filter(({url}) => !event.tabs.some(tab => tab.url === url))
      const next = {...panel, pages: event.tabs, sleeping}
      const isGone =
        panel.active !== null && panel.active !== FILES && !tabIds(next).includes(panel.active)
      return {
        pages: event.tabs,
        sleeping,
        active: isGone ? (tabIds(next).at(-1) ?? null) : panel.active,
      }
    })
  } else if (event.type === 'browserShown') {
    change(event.chatId, () => ({isOpen: true, active: event.tabId}))
  } else if (event.type === 'item' && event.item.content.type === 'view') {
    const {view} = event.item.content
    // The app opens the pages by itself, and the rest is read in the chat.
    if (view.kind === 'file') panel.openView(event.item.chatId, event.item.id, view)
  }
}

/** Sleeping pages that are loading, with their chat. */
const waking = new Set<string>()

export const panel = {
  setOpen: (chatId: string, isOpen: boolean) => change(chatId, () => ({isOpen, isWide: false})),

  setWide: (chatId: string, isWide: boolean) =>
    change(chatId, ({isOpen}) => ({isWide, isOpen: isOpen || isWide})),

  select: (chatId: string, active: string | null) => {
    change(chatId, () => ({active, isOpen: true}))
    if (panels.get(chatId)?.pages.some(({id}) => id === active)) app.selectTab(active as string)
  },

  /** Shows something in a tab. The same thing goes back to the tab it had. */
  openView: (chatId: string, id: string, view: OpenView['view']) =>
    change(chatId, panel => ({
      isOpen: true,
      active: id,
      views: panel.views.some(open => open.id === id)
        ? panel.views.map(open => (open.id === id ? {id, view} : open))
        : [...panel.views, {id, view}],
    })),

  openFile: (chatId: string, path: string) => {
    const {id, view} = fileView(path)
    panel.openView(chatId, id, view)
  },

  /** Adds a tab whose page loads when the person looks at it. */
  leaveReady: (chatId: string, {url, title}: Omit<SleepingPage, 'id'>) =>
    change(chatId, ({sleeping}) => ({
      sleeping: [...sleeping, {id: `${SLEEPING}${url}`, url, title}],
    })),

  /** Loads a sleeping page, in a tab of the browser. */
  wake: async (chatId: string, id: string) => {
    const page = panels.get(chatId)?.sleeping.find(page => page.id === id)
    const key = `${chatId} ${id}`
    if (!page || waking.has(key)) return
    waking.add(key)
    try {
      await app.openTab(chatId, page.url)
    } finally {
      waking.delete(key)
      change(chatId, ({sleeping}) => ({sleeping: sleeping.filter(page => page.id !== id)}))
    }
  },

  /** Without `place`, everything the assistant has made. */
  openFiles: (chatId: string, place: string = RESULTS) =>
    change(chatId, panel => ({
      isOpen: true,
      active: FILES,
      place,
      cameFrom: panel.place === place ? panel.cameFrom : panel.place,
    })),

  /** Goes to the page if it is open, or opens it. */
  openPage: async (chatId: string, url: string) => {
    const {pages = [], sleeping = []} = panels.get(chatId) ?? {}
    const open = [...pages, ...sleeping].find(page => page.url === url)
    if (open) {
      panel.select(chatId, open.id)
    } else {
      await app.openTab(chatId, url)
    }
  },

  close: (chatId: string, id: string) => {
    if (panels.get(chatId)?.pages.some(page => page.id === id)) {
      app.closeTab(id)
      return
    }
    change(chatId, panel => {
      const views = panel.views.filter(open => open.id !== id)
      const sleeping = panel.sleeping.filter(page => page.id !== id)
      const left = tabIds({...panel, views, sleeping})
      const active = panel.active === id ? (left.at(-1) ?? null) : panel.active
      return {views, sleeping, active}
    })
  },

  /** The chat of a draft was created: it keeps what was open, besides what already opened in it. */
  adopt: (from: string, to: string) => {
    const draft = panels.get(from) ?? EMPTY
    restored.add(to)
    change(to, ({pages, views, active}) => ({
      ...draft,
      pages: pages.length ? pages : draft.pages,
      views: [...draft.views, ...views],
      active: active ?? draft.active,
    }))
    panel.forget(from)
  },

  forget: (chatId: string) => {
    panels.delete(chatId)
    for (const listener of listeners) listener()
    remember(chatId)
  },
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function usePanel(chatId: string): PanelState {
  return useSyncExternalStore(subscribe, () => panels.get(chatId) ?? EMPTY)
}
