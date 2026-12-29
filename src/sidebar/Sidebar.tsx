import {Bot, NotebookPen, Plug, RotateCw, Search, Settings, SquarePen, Trash2} from 'lucide-react'
import type {KeyboardEvent, ReactNode} from 'react'
import {JustoLogo} from '../components/JustoLogo.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {ResizeHandle} from '../components/ResizeHandle.tsx'
import {ScrollArea} from '../components/ScrollArea.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {useAppVersion} from '../lib/appVersion.ts'
import {isWindows, keysText} from '../lib/system.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {ProjectItems} from '../menus/ProjectItems.tsx'
import type {SettingsSection} from '../settings/SettingsDialog.tsx'
import {ChatRow} from './ChatRow.tsx'
import {groupChats} from './chatGroups.ts'
import {ProjectSwitcher} from './ProjectSwitcher.tsx'
import {SidebarButton} from './SidebarButton.tsx'
import {SIDEBAR_WIDTHS, useSidebar} from './sidebarLayout.ts'

/** What all the rows of the sidebar share. */
const ROW =
  'flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-sm text-foreground/80'

const SETTINGS: {section: SettingsSection; icon: ReactNode}[] = [
  {section: 'assistants', icon: <Bot className="size-4" />},
  {section: 'project', icon: <Plug className="size-4" />},
  {section: 'instructions', icon: <NotebookPen className="size-4" />},
  {section: 'deleted', icon: <Trash2 className="size-4" />},
]

/** The brand and its chats, over the gray of the window. */
export function Sidebar({
  onSearch,
  onAddProject,
  onOpenSettings,
}: {
  onSearch: () => void
  onAddProject: () => void
  onOpenSettings: (section: SettingsSection) => void
}) {
  const {chats, chat, pinnedChats, selectChat} = useApp()
  const sidebar = useSidebar()
  return (
    <>
      <nav style={{width: sidebar.width}} className="flex shrink-0 flex-col">
        {/* The buttons of the window are here. In Windows they have a bar of their own. */}
        {isWindows ? null : (
          <div data-tauri-drag-region className="flex h-12 shrink-0 items-center justify-end">
            <SidebarButton />
          </div>
        )}
        <div className="flex flex-col gap-2 pl-2">
          <ContextMenu
            items={<ProjectItems onAdd={onAddProject} onOpenSettings={onOpenSettings} />}
          >
            <div className="flex flex-col">
              <ProjectSwitcher onAdd={onAddProject} />
            </div>
          </ContextMenu>
          <div className="flex flex-col gap-px">
            <button
              type="button"
              aria-current={chat === null ? 'page' : undefined}
              onClick={() => selectChat(null)}
              className={`group ${ROW} hover:bg-zinc-950/4 aria-[current]:bg-card aria-[current]:text-foreground aria-[current]:shadow-card`}
            >
              <SquarePen className="size-4 shrink-0 text-muted-foreground" />
              <span className="min-w-0 flex-1 truncate">{copy.sidebar.newChat}</span>
              <Shortcut>⌘N</Shortcut>
            </button>
            <button type="button" onClick={onSearch} className={`group ${ROW} hover:bg-zinc-950/4`}>
              <Search className="size-4 shrink-0 text-muted-foreground" />
              <span className="min-w-0 flex-1 truncate">{copy.sidebar.search}</span>
              <Shortcut>⌘K</Shortcut>
            </button>
          </div>
        </div>
        <ScrollArea className="flex-1 pt-4 pb-2 pl-2" onKeyDown={moveInList}>
          {chats.length ? (
            groupChats(chats, pinnedChats, new Date()).map(group => (
              <section key={group.title} className="not-first:pt-4">
                <h2 className="px-2.5 pb-1 text-xs font-medium text-muted-foreground">
                  {group.title}
                </h2>
                <ul role="list" className="flex flex-col gap-px">
                  {group.chats.map(item => (
                    <ChatRow key={item.id} chat={item} isCurrent={item.id === chat?.id} />
                  ))}
                </ul>
              </section>
            ))
          ) : (
            <p className="px-2.5 pt-2 text-sm text-pretty text-muted-foreground">
              {copy.sidebar.noChats}
            </p>
          )}
        </ScrollArea>
        <div className="flex flex-col gap-1 pt-1 pb-1 pl-2">
          <RemovedNotice />
          <UpdateButton />
          <div className="flex items-center gap-2">
            <ContextMenu
              items={SETTINGS.map(({section, icon}) => (
                <MenuItem key={section} icon={icon} onSelect={() => onOpenSettings(section)}>
                  {copy.settings.sections[section]}
                </MenuItem>
              ))}
            >
              <button
                type="button"
                onClick={() => onOpenSettings('assistants')}
                className={`${ROW} min-w-0 hover:bg-zinc-950/4 data-[state=open]:bg-zinc-950/6`}
              >
                <Settings className="size-4 shrink-0 text-muted-foreground" />
                <span className="min-w-0 flex-1 truncate">{copy.sidebar.settings}</span>
              </button>
            </ContextMenu>
            <JustoLogo className="mr-2.5 h-3.5 text-foreground/45" />
          </div>
        </div>
      </nav>
      {sidebar.isFloating ? (
        <div className="w-2" />
      ) : (
        <ResizeHandle
          label={copy.sidebar.resize}
          side="left"
          width={sidebar.width}
          min={SIDEBAR_WIDTHS.min}
          max={SIDEBAR_WIDTHS.max}
          onResize={sidebar.resize}
          onKeep={sidebar.keepWidth}
          onReset={() => {
            sidebar.resize(SIDEBAR_WIDTHS.usual)
            sidebar.keepWidth(SIDEBAR_WIDTHS.usual)
          }}
        />
      )}
    </>
  )
}

/** The up and down arrows go from one chat to another, as in every list of the Mac. */
function moveInList(event: KeyboardEvent<HTMLElement>) {
  const step = {ArrowDown: 1, ArrowUp: -1}[event.key]
  if (!step || !(event.target instanceof HTMLButtonElement)) return
  const rows = [...event.currentTarget.querySelectorAll<HTMLElement>('[data-chat]')]
  const next = rows[rows.indexOf(event.target) + step]
  if (!next) return
  event.preventDefault()
  next.focus()
}

/** The keys that do the same as a row, while the pointer is over it. */
function Shortcut({children}: {children: string}) {
  return (
    <kbd className="shrink-0 font-sans text-xs text-muted-foreground opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100">
      {keysText(children)}
    </kbd>
  )
}

/** A new version is ready. Without this it waits until the person leaves the app. */
function UpdateButton() {
  const version = useAppVersion()
  if (version?.update?.kind !== 'ready') return null
  return (
    <button
      type="button"
      onClick={app.restartToUpdate}
      className={`${ROW} animate-rise bg-card font-medium shadow-card hover:text-foreground`}
    >
      <RotateCw className="size-4 shrink-0 text-muted-foreground" />
      <span className="min-w-0 flex-1 truncate">{copy.updates.restart}</span>
    </button>
  )
}

/** What was deleted, while it can come back. */
function RemovedNotice() {
  const {removedChat, undoRemoval} = useApp()
  return (
    <div role="status" className="empty:-mb-1">
      {removedChat ? (
        <div
          key={removedChat.id}
          className="animate-rise flex items-center gap-2 rounded-lg bg-zinc-900 py-1 pr-1 pl-3 text-sm text-white shadow-popup"
        >
          <span className="min-w-0 flex-1 truncate">{copy.sidebar.deleted}</span>
          <button
            type="button"
            onClick={undoRemoval}
            className="h-7 shrink-0 rounded-md px-2 font-medium hover:bg-white/15 focus-visible:outline-white"
          >
            {copy.common.undo}
          </button>
        </div>
      ) : null}
    </div>
  )
}
