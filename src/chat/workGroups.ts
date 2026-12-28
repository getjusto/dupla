/** Puts together what the assistant did several times in a row, so its work reads as a summary. */
import {copy} from '../copy.ts'
import type {Activity, ChatItem} from '../types/index.ts'
import {type ItemOf, isOf} from './turns.ts'

export interface WorkGroup {
  /** The first of its items. */
  id: string
  items: ItemOf<'activity'>[]
}

/** What makes two things the same for a summary. */
function kindOf(activity: Activity): string {
  if (activity.kind === 'program') return `${activity.provider}/${activity.onlyReads}`
  if (activity.kind === 'mcp') return `mcp/${activity.server}`
  return activity.kind
}

/** Only what ended well: a failure, or what still runs, is read on its own. */
function canJoin(item: ChatItem): item is ItemOf<'activity'> {
  return isOf('activity')(item) && item.content.status === 'completed'
}

export function groupWork(work: ChatItem[]): (ChatItem | WorkGroup)[] {
  const rows: (ChatItem | WorkGroup)[] = []
  for (const item of work) {
    const last = rows.at(-1)
    if (!canJoin(item) || !last) {
      rows.push(item)
      continue
    }
    const known = 'items' in last ? last.items : canJoin(last) ? [last] : []
    const [first] = known
    if (first && kindOf(first.content.activity) === kindOf(item.content.activity)) {
      rows[rows.length - 1] = {id: first.id, items: [...known, item]}
    } else rows.push(item)
  }
  return rows
}

export function groupText({items}: WorkGroup): string {
  const activity = items[0]?.content.activity
  if (!activity) return ''
  const {several} = copy.activity
  if (activity.kind === 'mcp') return several.mcp(items.length, activity.server)
  if (activity.kind !== 'program') return several[activity.kind](items.length)
  const text = activity.onlyReads ? several.programRead : several.programWrite
  return text(items.length, activity.provider)
}
