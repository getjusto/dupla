/** What the files look like, as the system draws them. Kept, so going back to a folder shows them at once. */
import {useEffect, useSyncExternalStore} from 'react'
import {app} from './app.ts'
import {useWorkspace} from './appState.ts'
import {extensionOf} from './files.ts'

const SIZE = 256
const MAX_KEPT = 400
/** The system draws each one in a process of its own. */
const MAX_AT_ONCE = 6
/** The system can't draw these, or would open them as a page, with what they ask the internet. */
const WITHOUT_PICTURE = new Set(['', 'html', 'svg', 'css', 'js', 'py', 'mp3', 'm4a', 'wav'])

/** An address for each picture, or `null` if the file has none. The last ones used at the end. */
const pictures = new Map<string, string | null>()
const asked = new Set<string>()
const listeners = new Set<() => void>()

/** The ones that wait for their turn: the last ones are what the person looks at now. */
const waiting: (() => Promise<void>)[] = []
let drawing = 0

function next() {
  const draw = drawing < MAX_AT_ONCE ? waiting.pop() : undefined
  if (!draw) return
  drawing += 1
  draw().finally(() => {
    drawing -= 1
    next()
  })
  next()
}

function ask(key: string, workspaceId: string, path: string) {
  if (asked.has(key)) return
  asked.add(key)
  waiting.push(() => load(key, workspaceId, path))
  next()
}

async function load(key: string, workspaceId: string, path: string) {
  const address = await app.thumbnail(workspaceId, path, SIZE).then(
    png => URL.createObjectURL(new Blob([png], {type: 'image/png'})),
    () => null,
  )
  pictures.set(key, address)
  for (const [oldest, address] of pictures) {
    if (pictures.size <= MAX_KEPT) break
    if (address) URL.revokeObjectURL(address)
    pictures.delete(oldest)
    asked.delete(oldest)
  }
  for (const listener of listeners) listener()
}

/**
 * An address for what a file looks like. `undefined` while it is drawn, and `null` when there is
 * nothing to see. Nothing is drawn until `isWanted`.
 */
export function useThumbnail(
  path: string,
  version = 0,
  isWanted = true,
): string | null | undefined {
  const {id} = useWorkspace()
  const hasPicture = !WITHOUT_PICTURE.has(extensionOf(path))
  const key = `${id}:${path}:${version}`
  useEffect(() => {
    if (hasPicture && isWanted) ask(key, id, path)
  }, [hasPicture, isWanted, key, id, path])
  const address = useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => pictures.get(key),
  )
  return hasPicture ? address : null
}
