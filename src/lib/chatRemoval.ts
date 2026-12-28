import {useCallback, useEffect, useState} from 'react'
import type {Chat} from '../types/index.ts'
import {app} from './app.ts'

/** Later it is still in the settings of the project. */
const UNDO_MS = 6000

export interface ChatRemoval {
  /** The last one deleted, for a moment: to bring it back at once. */
  removedChat: Chat | null
  removeChat: (chat: Chat) => void
  undoRemoval: () => void
}

/** Deleting asks nothing: the chat goes away at once, and it can come back for a month. */
export function useChatRemoval(onRestored: (chat: Chat) => void): ChatRemoval {
  const [removedChat, setRemovedChat] = useState<Chat | null>(null)

  useEffect(() => {
    if (!removedChat) return
    const timer = setTimeout(() => setRemovedChat(null), UNDO_MS)
    return () => clearTimeout(timer)
  }, [removedChat])

  const removeChat = useCallback(async (chat: Chat) => {
    try {
      await app.deleteChat(chat.id)
      setRemovedChat(chat)
    } catch (error) {
      console.error('Could not delete a chat', error)
    }
  }, [])

  const undoRemoval = useCallback(async () => {
    if (!removedChat) return
    setRemovedChat(null)
    try {
      onRestored(await app.restoreChat(removedChat.id))
    } catch (error) {
      // It was erased for good meanwhile, in the settings.
      console.error('Could not bring a chat back', error)
    }
  }, [removedChat, onRestored])

  return {removedChat, removeChat, undoRemoval}
}
