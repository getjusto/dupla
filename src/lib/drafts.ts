/** What is being written in each chat. It is still there after closing the app. */
import {useSyncExternalStore} from 'react'
import {app} from './app.ts'

/** The core reads it too, to know which attachments are waiting to be sent (`app.rs`). */
const PREFERENCE = 'drafts'
const SAVE_MS = 500

let drafts: ReadonlyMap<string, string> = new Map()
const listeners = new Set<() => void>()
let timer: ReturnType<typeof setTimeout> | undefined

export function draftOf(chatId: string): string {
  return drafts.get(chatId) ?? ''
}

export function keepDraft(chatId: string, text: string) {
  if (draftOf(chatId) === text) return
  const next = new Map(drafts)
  if (text.trim()) next.set(chatId, text)
  else next.delete(chatId)
  drafts = next
  for (const listener of listeners) listener()
  clearTimeout(timer)
  timer = setTimeout(saveDrafts, SAVE_MS)
}

/** Without waiting for the person to stop writing. */
export function saveDrafts() {
  clearTimeout(timer)
  app.setPreference(PREFERENCE, JSON.stringify(Object.fromEntries(drafts)))
}

/** Reads the ones of the last time. Before any chat is on the screen. */
export async function loadDrafts() {
  try {
    const stored: Record<string, string> = JSON.parse((await app.preference(PREFERENCE)) ?? '{}')
    drafts = new Map([...Object.entries(stored), ...drafts])
  } catch (error) {
    console.error('Could not read the drafts', error)
  }
}

export function useHasDraft(chatId: string): boolean {
  return useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => drafts.has(chatId),
  )
}
