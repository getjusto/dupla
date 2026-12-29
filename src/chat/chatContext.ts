import {createContext} from 'react'
import type {OpenView} from '../lib/panelStore.ts'

/** What the messages of a chat can open beside it. */
export interface ChatActions {
  chatId: string
  openFile: (path: string) => void
  /** A folder of what the assistant has made, or all of it. */
  openFiles: (folder?: string) => void
  openPage: (url: string) => void
  /** All of something that the assistant showed. */
  openView: (id: string, view: OpenView['view']) => void
}

export const ChatContext = createContext<ChatActions>({
  chatId: '',
  openFile: () => {},
  openFiles: () => {},
  openPage: () => {},
  openView: () => {},
})
