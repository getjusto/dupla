/** What the person asks often in each project. */
import {useEffect, useSyncExternalStore} from 'react'
import {app} from './app.ts'
import {withFileNames} from './references.ts'

export interface FrequentRequest {
  id: string
  /** As it goes in a message, with its files. */
  text: string
}

const MAX_REQUESTS = 30
const NOTHING: readonly FrequentRequest[] = []

const workspaces = new Map<string, readonly FrequentRequest[]>()
const listeners = new Set<() => void>()

/** The core reads it too, to know which attachments are still wanted (`app.rs`). */
function preferenceOf(workspaceId: string): string {
  return `requests.${workspaceId}`
}

function keep(workspaceId: string, requests: readonly FrequentRequest[]) {
  workspaces.set(workspaceId, requests)
  for (const listener of listeners) listener()
}

function change(workspaceId: string, requests: readonly FrequentRequest[]) {
  keep(workspaceId, requests)
  app.setPreference(preferenceOf(workspaceId), JSON.stringify(requests))
}

/** Its first line, which is how the person recognizes it. */
export function requestTitle(text: string): string {
  const lines = withFileNames(text).split('\n')
  return lines.find(line => line.trim())?.trim() ?? ''
}

export const requests = {
  /** The last one goes first. The same one again only moves there. */
  add: async (workspaceId: string, text: string) => {
    await load(workspaceId)
    const known = workspaces.get(workspaceId) ?? NOTHING
    const others = known.filter(request => request.text !== text.trim())
    const request = {id: crypto.randomUUID(), text: text.trim()}
    change(workspaceId, [request, ...others].slice(0, MAX_REQUESTS))
  },

  /** Answers how to bring it back. */
  remove: (workspaceId: string, id: string) => {
    const known = workspaces.get(workspaceId) ?? NOTHING
    change(
      workspaceId,
      known.filter(request => request.id !== id),
    )
    return () => change(workspaceId, known)
  },
}

/** Reads them once: adding one before would lose the ones there are. */
async function load(workspaceId: string) {
  if (workspaces.has(workspaceId)) return
  const stored = await app.preference(preferenceOf(workspaceId))
  if (workspaces.has(workspaceId)) return
  try {
    keep(workspaceId, JSON.parse(stored ?? '[]'))
  } catch {
    keep(workspaceId, NOTHING)
  }
}

export function useRequests(workspaceId: string): readonly FrequentRequest[] {
  useEffect(() => {
    load(workspaceId)
  }, [workspaceId])
  return useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => workspaces.get(workspaceId) ?? NOTHING,
  )
}
