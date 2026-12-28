/** A message the person wants to see, in a chat that may not be on the screen yet. */
import {useSyncExternalStore} from 'react'

export interface Jump {
  chatId: string
  itemId: string
  /** What they looked for, to mark it there. */
  search: string
}

let current: Jump | null = null
const listeners = new Set<() => void>()

export function jumpTo(jump: Jump | null) {
  current = jump
  for (const listener of listeners) listener()
}

/** `null` once someone went there. */
export function useJump(chatId: string): Jump | null {
  const jump = useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => current,
  )
  return jump?.chatId === chatId ? jump : null
}
