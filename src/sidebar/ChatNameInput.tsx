import {useRef} from 'react'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {isForMenu} from '../menus/place.ts'
import type {Chat} from '../types/index.ts'

/** Takes the place of the name of a chat while it is written again. */
export function ChatNameInput({
  chat,
  onClose,
  className,
}: {
  chat: Chat
  onClose: () => void
  className: string
}) {
  const {updateChat} = useApp()
  const isCancelled = useRef(false)
  return (
    <input
      name="title"
      aria-label={copy.sidebar.renameChatLabel}
      defaultValue={chat.title}
      maxLength={120}
      ref={input => input?.select()}
      onBlur={async event => {
        if (isForMenu(event)) return
        const title = event.currentTarget.value.trim()
        onClose()
        if (isCancelled.current || !title || title === chat.title) return
        updateChat(await app.renameChat(chat.id, title))
      }}
      onKeyDown={event => {
        if (event.key === 'Escape') isCancelled.current = true
        if (event.key === 'Enter' || event.key === 'Escape') event.currentTarget.blur()
      }}
      className={`rounded-lg bg-card text-sm ring-1 ring-zinc-950/15 select-text ${className}`}
    />
  )
}
