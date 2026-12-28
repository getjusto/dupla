import {createContext} from 'react'
import type {View} from '../types/index.ts'

/** What the messages of a chat can open beside it. */
export interface ChatActions {
  chatId: string
  openFile: (path: string) => void
  /** A folder of what the assistant has made, or all of it. */
  openFiles: (folder?: string) => void
  openPage: (url: string) => void
  openView: (id: string, view: View) => void
}

export const ChatContext = createContext<ChatActions>({
  chatId: '',
  openFile: () => {},
  openFiles: () => {},
  openPage: () => {},
  openView: () => {},
})
