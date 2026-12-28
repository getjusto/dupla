/** What the app tells about something the person did, for a moment. Only the last one. */
import {useSyncExternalStore} from 'react'

export interface Notice {
  text: string
  /** It is still happening: it stays until another one takes its place. */
  isBusy?: boolean
  isError?: boolean
  /** Something else to do with it, such as undoing it. */
  action?: {label: string; run: () => void}
}

/** To read a short one. An action needs time to decide. */
const SHOWN_MS = 3500
const SHOWN_WITH_ACTION_MS = 7000

let current: Notice | null = null
let timer: ReturnType<typeof setTimeout> | undefined
const listeners = new Set<() => void>()

export function notify(notice: Notice | null) {
  current = notice
  clearTimeout(timer)
  if (notice && !notice.isBusy) {
    const time = notice.action || notice.isError ? SHOWN_WITH_ACTION_MS : SHOWN_MS
    timer = setTimeout(() => notify(null), time)
  }
  for (const listener of listeners) listener()
}

export function useNotice(): Notice | null {
  return useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => current,
  )
}
