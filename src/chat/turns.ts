/** Orders the items of a chat as it is read: each message with the work and the answer to it. */
import type {ChatItem, ItemContent} from '../types/index.ts'

/** An item whose content is of one type. */
export type ItemOf<Type extends ItemContent['type']> = ChatItem & {
  content: Extract<ItemContent, {type: Type}>
}

/** A file an answer left. */
export interface MadeFile {
  path: string
  /** An answer before left it too: this one changed it. */
  isUpdate: boolean
}

export interface Turn {
  id: string
  /** What the person wrote. `null` when the chat was cut before it. */
  message: ItemOf<'user'> | null
  /** What the assistant did and said along the way. */
  work: ChatItem[]
  /** What it showed or needs, apart from its work. */
  shown: ChatItem[]
  /** The end of the answer. */
  answer: ItemOf<'assistant'> | null
  /** What it left in the files, besides what it already showed. */
  files: MadeFile[]
  /** What it deleted from the files. */
  removed: string[]
  /** How long it took. `null` while it works. */
  milliseconds: number | null
  wasStopped: boolean
  /** The app closed in the middle. */
  wasInterrupted: boolean
  /** When it began, or went on after it was cut. */
  startedAt: number
  /** Everything it comes from: the same ones make the same turn. */
  items: readonly ChatItem[]
}

export function isOf<Type extends ItemContent['type']>(type: Type) {
  return (item: ChatItem): item is ItemOf<Type> => item.content.type === type
}

/** What it showed, what it can't go on without, and how it ended if it was badly. */
function isShown({content}: ChatItem): boolean {
  switch (content.type) {
    case 'view':
    case 'error':
      return true
    case 'feedback':
      return content.status !== 'declined'
    case 'approval':
    case 'question':
      return content.status === 'waiting'
    default:
      return false
  }
}

function isViewOf(path: string) {
  return ({content}: ChatItem) =>
    content.type === 'view' && content.view.kind === 'file' && content.view.path === path
}

/** Work that the person has to see even when the rest is closed. */
export function isNotable({content}: ChatItem): boolean {
  return content.type === 'activity' && content.status === 'denied'
}

/** The items of each turn. */
function split(items: readonly ChatItem[]): ChatItem[][] {
  const groups: ChatItem[][] = []
  let isOpen = false
  for (const item of items) {
    // A message sent while the assistant works goes with what it is doing.
    if (!groups.length || (isOf('user')(item) && !isOpen)) {
      groups.push([])
      isOpen = true
    }
    groups.at(-1)?.push(item)
    if (isOf('turnDone')(item)) isOpen = false
    if (isOf('turnResumed')(item)) isOpen = true
  }
  return groups
}

/** `known` are the files that the turns before it left. */
function toTurn(items: readonly ChatItem[], known: ReadonlySet<string>): Turn {
  const [first] = items as [ChatItem]
  const isFromPerson = isOf('user')(first)
  const turn: Turn = {
    id: first.id,
    message: isFromPerson ? first : null,
    work: [],
    shown: [],
    answer: null,
    files: [],
    removed: [],
    milliseconds: null,
    wasStopped: false,
    wasInterrupted: false,
    startedAt: first.createdAt,
    items,
  }
  /** Before the assistant went on. */
  let worked = 0
  for (const item of isFromPerson ? items.slice(1) : items) {
    if (isOf('turnDone')(item)) {
      const {milliseconds, wasStopped, wasInterrupted, files, removed} = item.content
      turn.milliseconds = worked + milliseconds
      turn.wasStopped = wasStopped
      turn.wasInterrupted = wasInterrupted
      turn.removed = [...new Set([...turn.removed, ...removed])]
      const paths = new Set([...turn.files.map(({path}) => path), ...files])
      turn.files = [...paths]
        .filter(path => !turn.shown.some(isViewOf(path)))
        .map(path => ({path, isUpdate: known.has(path)}))
    } else if (isOf('turnResumed')(item)) {
      worked = turn.milliseconds ?? 0
      turn.milliseconds = null
      turn.wasStopped = false
      turn.wasInterrupted = false
      turn.startedAt = item.createdAt
      // It is being solved.
      turn.shown = turn.shown.filter(shown => !isOf('error')(shown))
    } else if (isShown(item)) turn.shown.push(item)
    // One the person didn't want to send leaves nothing.
    else if (!isOf('feedback')(item)) turn.work.push(item)
  }
  const answer = turn.work.at(-1)
  if (answer && isOf('assistant')(answer)) {
    turn.answer = answer
    turn.work.pop()
  }
  return turn
}

function isSame(items: readonly ChatItem[], others: readonly ChatItem[] | undefined): boolean {
  return items.length === others?.length && items.every((item, index) => item === others[index])
}

/**
 * `previous` is what this answered before, with fewer items. The turns that didn't change are the
 * same objects: only the last one is drawn again while the assistant writes.
 */
export function toTurns(items: readonly ChatItem[], previous: readonly Turn[] = []): Turn[] {
  const known = new Set<string>()
  // A turn depends on the files of the ones before it.
  let isUnchanged = true
  return split(items).map((group, index) => {
    const before = previous[index]
    isUnchanged &&= isSame(group, before?.items)
    const turn = isUnchanged && before ? before : toTurn(group, known)
    for (const item of group) {
      if (isOf('turnDone')(item)) for (const path of item.content.files) known.add(path)
    }
    return turn
  })
}
