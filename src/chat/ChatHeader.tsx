import {ChevronDown, PanelRight, SquarePen} from 'lucide-react'
import {useState} from 'react'
import {IconButton} from '../components/Button.tsx'
import {Menu} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useApp} from '../lib/appState.ts'
import {isWindows, UNDER_WINDOW_BUTTONS} from '../lib/system.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {ChatMenuItems} from '../sidebar/ChatMenuItems.tsx'
import {ChatNameInput} from '../sidebar/ChatNameInput.tsx'
import {SidebarButton} from '../sidebar/SidebarButton.tsx'
import {useSidebar} from '../sidebar/sidebarLayout.ts'
import type {Chat} from '../types/index.ts'

/** The bar over the chat, which also moves the window. */
export function ChatHeader({
  isPanelOpen,
  onTogglePanel,
}: {
  isPanelOpen: boolean
  onTogglePanel: () => void
}) {
  const {chat, selectChat} = useApp()
  const sidebar = useSidebar()
  return (
    <header
      data-tauri-drag-region
      // Without the sidebar, the buttons of the window are over this bar.
      className={`flex h-12 shrink-0 items-center gap-1 pr-2 ${sidebar.isOpen ? 'pl-3' : UNDER_WINDOW_BUTTONS}`}
    >
      {sidebar.isOpen ? null : (
        <>
          {isWindows ? null : <SidebarButton />}
          <IconButton label={copy.sidebar.newChat} keys="⌘N" onClick={() => selectChat(null)}>
            <SquarePen className="size-4" />
          </IconButton>
        </>
      )}
      <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center">
        {chat ? <ChatTitle key={chat.id} chat={chat} /> : null}
      </div>
      <IconButton
        label={isPanelOpen ? copy.chat.hidePanel : copy.chat.showPanel}
        keys="⌘J"
        aria-pressed={isPanelOpen}
        onClick={onTogglePanel}
      >
        <PanelRight className="size-4" />
      </IconButton>
    </header>
  )
}

/** The name of the chat, which opens what can be done with it. */
function ChatTitle({chat}: {chat: Chat}) {
  const [isRenaming, setIsRenaming] = useState(false)
  if (isRenaming) {
    return (
      <ChatNameInput
        chat={chat}
        onClose={() => setIsRenaming(false)}
        className="h-7 w-full max-w-96 px-2"
      />
    )
  }
  const items = <ChatMenuItems chat={chat} onRename={() => setIsRenaming(true)} />
  return (
    <ContextMenu items={items}>
      <h1 className="flex min-w-0">
        <Menu
          trigger={
            <button
              type="button"
              title={chat.title}
              className="group flex h-7 min-w-0 items-center gap-1 rounded-lg px-2 text-sm font-medium hover:bg-zinc-950/4 data-[state=open]:bg-zinc-950/6"
            >
              <span className="truncate">{chat.title}</span>
              <ChevronDown className="size-3.5 shrink-0 text-muted-foreground opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100 group-data-[state=open]:opacity-100" />
            </button>
          }
        >
          {items}
        </Menu>
      </h1>
    </ContextMenu>
  )
}
