import {CircleStop, Copy, Mail, MailOpen, Pencil, Pin, PinOff, Trash2} from 'lucide-react'
import {conversationText} from '../chat/conversation.ts'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {copyText} from '../menus/clipboard.ts'
import type {Chat} from '../types/index.ts'

/** What can be done with a chat, from the list and from its own title. */
export function ChatMenuItems({
  chat,
  onRename,
}: {
  chat: Chat
  /** Lets write its name. Without it, here it can't be changed. */
  onRename?: () => void
}) {
  const {chat: shown, pinnedChats, pinChat, removeChat, unreadChats, markChat} = useApp()
  const isPinned = pinnedChats.has(chat.id)
  const isUnread = unreadChats.has(chat.id)
  const isShown = shown?.id === chat.id
  return (
    <>
      <MenuItem
        icon={isPinned ? <PinOff className="size-4" /> : <Pin className="size-4" />}
        onSelect={() => pinChat(chat.id, !isPinned)}
      >
        {isPinned ? copy.sidebar.unpin : copy.sidebar.pin}
      </MenuItem>
      {onRename ? (
        <MenuItem icon={<Pencil className="size-4" />} onSelect={onRename}>
          {copy.common.rename}
        </MenuItem>
      ) : null}
      {/* The one on the screen is being read. */}
      {isShown ? null : (
        <MenuItem
          icon={isUnread ? <MailOpen className="size-4" /> : <Mail className="size-4" />}
          onSelect={() => markChat(chat, !isUnread)}
        >
          {isUnread ? copy.menu.markRead : copy.menu.markUnread}
        </MenuItem>
      )}
      {/* The terminal keeps its own conversation. */}
      {chat.agent === 'claudeTerminal' ? null : (
        <MenuItem
          icon={<Copy className="size-4" />}
          onSelect={async () => copyText(conversationText(await app.chatItems(chat.id)))}
        >
          {copy.menu.copyChat}
        </MenuItem>
      )}
      <MenuSeparator />
      {chat.running && chat.agent !== 'claudeTerminal' ? (
        <MenuItem icon={<CircleStop className="size-4" />} onSelect={() => app.stopTurn(chat.id)}>
          {copy.menu.stopAnswer}
        </MenuItem>
      ) : null}
      <MenuItem
        icon={<Trash2 className="size-4" />}
        isDestructive
        onSelect={() => removeChat(chat)}
      >
        {copy.common.delete}
      </MenuItem>
    </>
  )
}
