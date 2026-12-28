/** Whether the assistant of each chat gives signs of life. Only while the app is open. */
import {useSyncExternalStore} from 'react'
import type {AppEvent} from '../types/index.ts'

export interface Liveness {
  /** The last thing that arrived from it. */
  heardAt: number
  /** It can't reach its maker, and is trying again. */
  isRetrying: boolean
}

const EMPTY: Liveness = {heardAt: 0, isRetrying: false}

const chats = new Map<string, Liveness>()
const listeners = new Set<() => void>()

export function applyToLiveness(event: AppEvent) {
  if (event.type === 'item' || event.type === 'delta') {
    const chatId = event.type === 'item' ? event.item.chatId : event.chatId
    // It changes with every piece of text: whoever needs the time looks at it by itself.
    const known = chats.get(chatId)
    if (known) known.heardAt = Date.now()
    else chats.set(chatId, {heardAt: Date.now(), isRetrying: false})
  } else if (event.type === 'retrying') {
    chats.set(event.chatId, {heardAt: Date.now(), isRetrying: event.isRetrying})
    for (const listener of listeners) listener()
  }
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function useLiveness(chatId: string): Liveness {
  return useSyncExternalStore(subscribe, () => chats.get(chatId) ?? EMPTY)
}
