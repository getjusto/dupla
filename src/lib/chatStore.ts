/**
 * The items of the chats. What arrives while an assistant works is kept here for every chat, so
 * switching to one in the middle of an answer shows all of it.
 */
import {useEffect, useSyncExternalStore} from 'react'
import type {AppEvent, ChatItem} from '../types/index.ts'
import {app} from './app.ts'

const EMPTY: ChatItem[] = []

/** Items by id, in order. A map keeps the position of an item when it changes. */
const chats = new Map<string, Map<string, ChatItem>>()
const snapshots = new Map<string, ChatItem[]>()
const listeners = new Set<() => void>()

function changed(chatId: string) {
  snapshots.delete(chatId)
  for (const listener of listeners) listener()
}

/** Text comes in many small pieces: drawing it with each one would take all the time. */
const TEXT_MS = 40
const written = new Set<string>()

function wrote(chatId: string) {
  if (!written.size) {
    setTimeout(() => {
      const chats = [...written]
      written.clear()
      for (const chatId of chats) changed(chatId)
    }, TEXT_MS)
  }
  written.add(chatId)
}

export function applyToChats(event: AppEvent) {
  if (event.type === 'item') {
    const items = chats.get(event.item.chatId) ?? new Map<string, ChatItem>()
    items.set(event.item.id, event.item)
    chats.set(event.item.chatId, items)
    changed(event.item.chatId)
  } else if (event.type === 'delta') {
    const items = chats.get(event.chatId)
    const item = items?.get(event.itemId)
    if (item?.content.type !== 'assistant' && item?.content.type !== 'reasoning') return
    const {type, text} = item.content
    items?.set(item.id, {...item, content: {type, text: text + event.text}})
    wrote(event.chatId)
  } else if (event.type === 'messageReturned') {
    if (chats.get(event.chatId)?.delete(event.itemId)) changed(event.chatId)
  }
}

/** The chat was deleted. */
export function forgetItems(chatId: string) {
  if (chats.delete(chatId)) changed(chatId)
}

async function load(chatId: string) {
  const stored = await app.chatItems(chatId)
  const items = new Map(stored.map(item => [item.id, item]))
  // What arrived as events is newer than what was read.
  for (const [id, item] of chats.get(chatId) ?? []) items.set(id, item)
  chats.set(chatId, items)
  changed(chatId)
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

function snapshot(chatId: string): ChatItem[] {
  const known = snapshots.get(chatId)
  if (known) return known
  const items = chats.get(chatId)
  if (!items) return EMPTY
  const current = [...items.values()]
  snapshots.set(chatId, current)
  return current
}

export function useChatItems(chatId: string): ChatItem[] {
  useEffect(() => {
    load(chatId).catch(error => console.error('Could not load a chat', error))
  }, [chatId])
  return useSyncExternalStore(subscribe, () => snapshot(chatId))
}
