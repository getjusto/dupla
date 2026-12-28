/** The order of the list of chats: what needs the person, and then as people remember the rest. */
import {copy} from '../copy.ts'
import type {Chat} from '../types/index.ts'

export interface ChatGroup {
  title: string
  chats: Chat[]
}

const months = new Intl.DateTimeFormat('es', {month: 'long'})
const monthsOfYears = new Intl.DateTimeFormat('es', {month: 'long', year: 'numeric'})

/** The first moment of the day that was `days` ago. */
function startOfDay(now: Date, days: number): number {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - days).getTime()
}

function titleOf(moment: number, now: Date): string {
  if (moment >= startOfDay(now, 0)) return copy.sidebar.today
  if (moment >= startOfDay(now, 1)) return copy.sidebar.yesterday
  if (moment >= startOfDay(now, 7)) return copy.sidebar.lastWeek
  if (moment >= startOfDay(now, 30)) return copy.sidebar.lastMonth
  const date = new Date(moment)
  const format = date.getFullYear() === now.getFullYear() ? months : monthsOfYears
  const month = format.format(date)
  return month.charAt(0).toUpperCase() + month.slice(1)
}

/**
 * First the ones that can't go on without the person, then the pinned ones, then the rest by date.
 * `chats` come with the most recent first, and so do the groups.
 */
export function groupChats(chats: Chat[], pinned: ReadonlySet<string>, now: Date): ChatGroup[] {
  const groups: ChatGroup[] = []
  const waiting = chats.filter(chat => chat.waitingFor)
  if (waiting.length) groups.push({title: copy.sidebar.needsYou, chats: waiting})
  const kept = chats.filter(({id, waitingFor}) => pinned.has(id) && !waitingFor)
  if (kept.length) groups.push({title: copy.sidebar.pinned, chats: kept})
  for (const chat of chats) {
    if (chat.waitingFor || pinned.has(chat.id)) continue
    const title = titleOf(chat.updatedAt, now)
    const last = groups.at(-1)
    if (last?.title === title) last.chats.push(chat)
    else groups.push({title, chats: [chat]})
  }
  return groups
}
