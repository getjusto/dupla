import {Ellipsis, MessageCircleQuestion, PenLine, ShieldQuestionMark} from 'lucide-react'
import {type ReactNode, useState} from 'react'
import {IconButton} from '../components/Button.tsx'
import {Menu} from '../components/Menu.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {useApp} from '../lib/appState.ts'
import {useHasDraft} from '../lib/drafts.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import type {Chat, WaitingFor} from '../types/index.ts'
import {ChatMenuItems} from './ChatMenuItems.tsx'
import {ChatNameInput} from './ChatNameInput.tsx'
import {useChatDrop} from './useChatDrop.ts'

/** At the end of a row, one at most: what it does, what is new, or what the person left there. */
const MARKS = {
  working: <Spinner className="size-3.5" />,
  unread: <span className="size-2 rounded-full bg-current" />,
  draft: <PenLine className="size-3.5 text-muted-foreground" />,
}

const lastUse = new Intl.DateTimeFormat('es', {dateStyle: 'long', timeStyle: 'short'})

/** A chat of the list, in one line: its name, and what it needs. */
export function ChatRow({chat, isCurrent}: {chat: Chat; isCurrent: boolean}) {
  const {selectChat, unreadChats} = useApp()
  const [isRenaming, setIsRenaming] = useState(false)
  const isWorking = chat.running && !chat.waitingFor && chat.agent !== 'claudeTerminal'
  const isUnread = unreadChats.has(chat.id)
  const hasDraft = useHasDraft(chat.id)
  const {zone, isOver} = useChatDrop(chat)
  const mark = isWorking ? 'working' : isUnread ? 'unread' : hasDraft && !isCurrent ? 'draft' : null

  if (isRenaming) {
    return (
      <li>
        <ChatNameInput
          chat={chat}
          onClose={() => setIsRenaming(false)}
          className="h-8 w-full px-2.5"
        />
      </li>
    )
  }
  const items = <ChatMenuItems chat={chat} onRename={() => setIsRenaming(true)} />
  return (
    <li
      className={`group relative rounded-lg ${isOver ? 'bg-primary/10 ring-2 ring-primary' : ''}`}
      {...zone}
    >
      <ContextMenu items={items}>
        <button
          type="button"
          data-chat
          onClick={() => selectChat(chat.id)}
          onDoubleClick={() => setIsRenaming(true)}
          aria-current={isCurrent ? 'page' : undefined}
          title={`${chat.title}\n${lastUse.format(chat.updatedAt)}`}
          className="flex min-h-8 w-full items-center gap-2 rounded-lg px-2.5 text-left text-sm text-foreground/80 group-focus-within:pr-8 group-hover:bg-zinc-950/4 group-hover:pr-8 data-[state=open]:bg-zinc-950/6 aria-[current]:bg-card aria-[current]:text-foreground aria-[current]:shadow-card"
        >
          <span className="flex min-w-0 flex-1 flex-col">
            <span
              className={`truncate ${chat.waitingFor ? 'pt-1' : ''} ${isUnread ? 'font-medium text-foreground' : ''}`}
            >
              {chat.title}
            </span>
            {chat.waitingFor ? <Need of={chat.waitingFor} /> : null}
          </span>
          {mark ? (
            <span
              role="img"
              aria-label={copy.sidebar[mark]}
              title={copy.sidebar[mark]}
              className="flex size-4 shrink-0 items-center justify-center text-primary group-focus-within:hidden group-hover:hidden"
            >
              {MARKS[mark]}
            </span>
          ) : null}
        </button>
      </ContextMenu>
      <div className="absolute inset-y-0 right-1 flex items-center">
        <Menu
          align="end"
          trigger={
            <IconButton
              label={copy.sidebar.chatOptions}
              className="size-6 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 data-[state=open]:opacity-100"
            >
              <Ellipsis className="size-4" />
            </IconButton>
          }
        >
          {items}
        </Menu>
      </div>
    </li>
  )
}

const NEED_ICONS: Record<WaitingFor, ReactNode> = {
  approval: <ShieldQuestionMark className="size-3.5 shrink-0" />,
  question: <MessageCircleQuestion className="size-3.5 shrink-0" />,
}

/** Why the chat can't go on alone. */
function Need({of}: {of: WaitingFor}) {
  return (
    <span className="flex items-center gap-1 pb-1 text-xs text-warning-foreground">
      {NEED_ICONS[of]}
      <span className="truncate">{copy.sidebar.needs[of]}</span>
    </span>
  )
}
