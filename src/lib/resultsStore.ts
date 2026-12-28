/**
 * What the assistants of each workspace have made for the person, and what of it the person hasn't
 * seen. Kept in one place: the files, the chat and the search show the same at the same moment.
 */
import {useEffect, useSyncExternalStore} from 'react'
import type {WorkspaceFile} from '../types/index.ts'
import {app} from './app.ts'
import {useWorkspace} from './appState.ts'
import {isFolder} from './files.ts'

/** While an assistant works they can change at any moment. */
const REFRESH_MS = 2000

interface Results {
  /** The last one first, with the folders that have none (`isFolder`). */
  files: WorkspaceFile[]
  /** Paths of the ones that appeared or changed since the person looked. */
  unseen: ReadonlySet<string>
}

const NOTHING: ReadonlySet<string> = new Set()

const workspaces = new Map<string, Results>()
const listeners = new Set<() => void>()

function keep(workspaceId: string, results: Results) {
  workspaces.set(workspaceId, results)
  for (const listener of listeners) listener()
}

function isSame(one: WorkspaceFile[], other: WorkspaceFile[]): boolean {
  return (
    one.length === other.length &&
    one.every(({path, size, modifiedAt}, index) => {
      const file = other[index]
      return file?.path === path && file.size === size && file.modifiedAt === modifiedAt
    })
  )
}

/** Reads them again. What the person changed (`isOwnChange`) isn't new for them. */
export async function refreshResults(workspaceId: string, isOwnChange = false) {
  const files = await app.files(workspaceId).catch(() => [])
  const known = workspaces.get(workspaceId)
  if (!known) {
    keep(workspaceId, {files, unseen: NOTHING})
    return
  }
  // The same list doesn't draw everything again.
  if (isSame(known.files, files)) return
  const before = new Map(known.files.map(({path, modifiedAt}) => [path, modifiedAt]))
  const isUnseen = ({path, modifiedAt}: WorkspaceFile) =>
    !isFolder(path) && (known.unseen.has(path) || (!isOwnChange && before.get(path) !== modifiedAt))
  keep(workspaceId, {files, unseen: new Set(files.filter(isUnseen).map(({path}) => path))})
}

/** The person saw one of them, or all. */
export function seeResults(workspaceId: string, path?: string) {
  const known = workspaces.get(workspaceId)
  if (!known?.unseen.size || (path && !known.unseen.has(path))) return
  const unseen = path ? new Set([...known.unseen].filter(other => other !== path)) : NOTHING
  keep(workspaceId, {...known, unseen})
}

/** Keeps the ones of the current workspace up to date while the component is mounted. */
export function useWatchResults(isWorking: boolean) {
  const {id} = useWorkspace()
  // It also reads them when the work ends: the last ones are from that moment.
  useEffect(() => {
    const refresh = () => refreshResults(id)
    refresh()
    window.addEventListener('focus', refresh)
    const timer = isWorking ? setInterval(refresh, REFRESH_MS) : undefined
    return () => {
      window.removeEventListener('focus', refresh)
      clearInterval(timer)
    }
  }, [id, isWorking])
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/**
 * The files of the current workspace and its empty folders (`isFolder`), the last one first.
 * `null` while they load.
 */
export function useResults(): WorkspaceFile[] | null {
  const {id} = useWorkspace()
  return useSyncExternalStore(subscribe, () => workspaces.get(id)?.files ?? null)
}

export function useUnseenResults(): ReadonlySet<string> {
  const {id} = useWorkspace()
  return useSyncExternalStore(subscribe, () => workspaces.get(id)?.unseen ?? NOTHING)
}
