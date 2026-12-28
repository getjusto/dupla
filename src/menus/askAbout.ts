import {createContext, useContext} from 'react'
import {addLine, hasComposer} from '../chat/composers.ts'
import {copy} from '../copy.ts'
import {useShownChat} from '../lib/appState.ts'

/** How to talk with the assistant about a text of what is on the screen. */
export interface AskAbout {
  label: string
  /** Leaves the beginning of a request in the message box. */
  run: (text: string) => void
}

/** What has a better way to name its text than quoting it, such as a file. */
export const AskAboutContext = createContext<AskAbout | null>(null)

/** The rest of a long one is understood. */
const MAX_LETTERS = 200

export function shortText(text: string): string {
  const line = text.replace(/\s+/g, ' ').trim()
  return line.length > MAX_LETTERS ? `${line.slice(0, MAX_LETTERS)}…` : line
}

/** `null` where there is nowhere to write. */
export function useAskAbout(): AskAbout | null {
  const given = useContext(AskAboutContext)
  const chatId = useShownChat()
  if (given || !chatId || !hasComposer(chatId)) return given
  return {
    label: copy.menu.askAboutText,
    run: text => addLine(chatId, copy.menu.aboutText(shortText(text))),
  }
}
