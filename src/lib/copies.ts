/** How much of each file is copied, while it is. */
import {useSyncExternalStore} from 'react'

/** From 0 to 1, by the id of the copy. */
const parts = new Map<string, number>()
const listeners = new Set<() => void>()

export function tellCopy(id: string, part: number) {
  if (part < 1) parts.set(id, part)
  else parts.delete(id)
  for (const listener of listeners) listener()
}

/** `null` when it isn't known yet: a small one ends before. */
export function useCopyPart(id: string): number | null {
  return useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => parts.get(id) ?? null,
  )
}
