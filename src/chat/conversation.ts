import {copy} from '../copy.ts'
import {withFileNames} from '../lib/references.ts'
import type {ChatItem} from '../types/index.ts'
import {isOf, toTurns} from './turns.ts'

/** What was said in a chat, to read it somewhere else. Without the work of the assistant. */
export function conversationText(items: ChatItem[]): string {
  return toTurns(items)
    .flatMap(({message, work, answer}) => [message, ...work.filter(isOf('user')), answer])
    .flatMap(item => {
      const text = item && withFileNames(item.content.text).trim()
      if (!text) return []
      return `${item.content.type === 'user' ? copy.menu.you : copy.menu.assistant}:\n${text}`
    })
    .join('\n\n')
}
