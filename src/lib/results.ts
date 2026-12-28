/** What the assistant has made, as the folders that the person goes through. */
import {kindOf} from '../files/formats.ts'
import type {WorkspaceFile} from '../types/index.ts'
import {fileName, isFolder} from './files.ts'
import {RESULTS} from './references.ts'
import {matches} from './search.ts'

export interface ResultFolder {
  path: string
  /** Of the files in it, also in its own folders. */
  count: number
  /** Of all of them. */
  size: number
  modifiedAt: number
  /** The last ones: what the folder looks like inside. */
  newest: WorkspaceFile[]
}

/** The ones that fit in the picture of a folder. */
const SHOWN_IN_FOLDER = 3

/** The folders that lead to a file or a folder of the results. The first one has no name. */
export function folderNames(path: string): string[] {
  return path.split('/').slice(1, -1)
}

/** Whether the panel of files can show it. */
export function isResult(path: string): boolean {
  return path === RESULTS || path.startsWith(`${RESULTS}/`)
}

export const ORDERS = ['newest', 'name', 'kind', 'size'] as const
export type Order = (typeof ORDERS)[number]

const words = new Intl.Collator('es', {numeric: true, sensitivity: 'base'})

/** `items` as the person wants them. They come with the last one first. */
export function inOrder<Item extends {path: string; size?: number}>(
  items: Item[],
  order: Order,
): Item[] {
  const byName = (a: Item, b: Item) => words.compare(fileName(a.path), fileName(b.path))
  switch (order) {
    case 'newest':
      return items
    case 'name':
      return items.toSorted(byName)
    case 'kind':
      return items.toSorted((a, b) => words.compare(kindOf(a.path), kindOf(b.path)) || byName(a, b))
    case 'size':
      return items.toSorted((a, b) => (b.size ?? 0) - (a.size ?? 0))
  }
}

/** What a folder has. `files` are all the results, the last one first, and so is the answer. */
export function contentsOf(files: WorkspaceFile[], folder: string) {
  const own: WorkspaceFile[] = []
  const folders = new Map<string, ResultFolder>()
  for (const file of files) {
    if (!file.path.startsWith(`${folder}/`)) continue
    const [name = '', ...rest] = file.path.slice(folder.length + 1).split('/')
    // The folder itself, when it is empty.
    if (!name) continue
    if (!rest.length) {
      own.push(file)
      continue
    }
    const path = `${folder}/${name}`
    const {size, modifiedAt} = file
    const known = folders.get(path) ?? {path, count: 0, size: 0, modifiedAt, newest: []}
    folders.set(path, known)
    if (isFolder(file.path)) continue
    known.count += 1
    known.size += size
    if (known.newest.length < SHOWN_IN_FOLDER) known.newest.push(file)
  }
  return {files: own, folders: [...folders.values()]}
}

/** The folders with this name, wherever they are. */
export function foldersCalled(files: WorkspaceFile[], search: string): ResultFolder[] {
  if (!search.trim()) return []
  const parents = new Set<string>([RESULTS])
  for (const {path} of files) {
    const steps = path.split('/').slice(0, -1)
    for (let depth = 1; depth <= steps.length; depth++) parents.add(steps.slice(0, depth).join('/'))
  }
  return [...parents]
    .flatMap(parent => contentsOf(files, parent).folders)
    .filter(({path}) => matches(fileName(path), search))
}
