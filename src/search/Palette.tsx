import {
  Files,
  Globe,
  LayoutDashboard,
  MessageCircle,
  PanelRight,
  Plus,
  Search,
  Settings,
  SquarePen,
} from 'lucide-react'
import {Dialog} from 'radix-ui'
import {type ReactNode, useEffect, useId, useMemo, useState} from 'react'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {Found} from '../components/Found.tsx'
import {ScrollArea} from '../components/ScrollArea.tsx'
import {copy} from '../copy.ts'
import {FileMenuItems} from '../files/FileMenu.tsx'
import {app} from '../lib/app.ts'
import {useApp, useWorkspace} from '../lib/appState.ts'
import {fileName, isFolder} from '../lib/files.ts'
import {jumpTo} from '../lib/jump.ts'
import {draftId, panel, usePanel} from '../lib/panelStore.ts'
import {RESULTS} from '../lib/references.ts'
import {folderNames} from '../lib/results.ts'
import {useResults} from '../lib/resultsStore.ts'
import {matches} from '../lib/search.ts'
import {keysText} from '../lib/system.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {LinkItems} from '../menus/LinkItems.tsx'
import {useCoverBrowser} from '../panel/coverBrowser.ts'
import {ProjectLogo} from '../projects/ProjectLogo.tsx'
import {ChatMenuItems} from '../sidebar/ChatMenuItems.tsx'
import type {ChatMatch} from '../types/index.ts'

/** The ones shown before writing anything. */
const RECENT_CHATS = 6
/** Shorter words are in almost every message. */
const MIN_LETTERS = 3
const MAX_FILES = 6
const WAIT_MS = 120

interface Command {
  id: string
  icon: ReactNode
  title: string
  /** What was said, under the title. */
  excerpt?: string
  detail?: string | undefined
  keys?: string
  /** What else can be done with it. */
  menu?: ReactNode
  run: () => void
}

interface Group {
  title: string
  commands: Command[]
}

/** Goes to a chat or a project, or does something, by writing its name. */
export function Palette({
  onAddProject,
  onOpenSettings,
  onClose,
}: {
  onAddProject: () => void
  onOpenSettings: () => void
  onClose: () => void
}) {
  useCoverBrowser()
  const list = useId()
  const [search, setSearch] = useState('')
  const [position, setPosition] = useState(0)
  const groups = useGroups(search.trim(), {onAddProject, onOpenSettings})
  const commands = groups.flatMap(group => group.commands)
  const current = commands[Math.min(position, commands.length - 1)]
  const run = (command: Command) => {
    onClose()
    command.run()
  }

  return (
    <Dialog.Root open onOpenChange={open => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-zinc-950/20" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed top-[12vh] left-1/2 z-50 flex max-h-[min(30rem,70vh)] w-[calc(100%---spacing(8))] max-w-xl -translate-x-1/2 flex-col overflow-hidden rounded-2xl bg-popover shadow-2xl ring-1 ring-zinc-950/10 outline-none"
        >
          <Dialog.Title className="sr-only">{copy.search.title}</Dialog.Title>
          <div className="flex items-center gap-3 border-b border-border/70 px-4">
            <Search className="size-4 shrink-0 text-muted-foreground" />
            <input
              type="text"
              role="combobox"
              name="command"
              aria-label={copy.search.title}
              aria-expanded
              aria-controls={list}
              aria-activedescendant={current ? `${list}-${current.id}` : undefined}
              placeholder={copy.search.placeholder}
              autoComplete="off"
              spellCheck={false}
              value={search}
              onChange={event => {
                setSearch(event.target.value)
                setPosition(0)
              }}
              onKeyDown={event => {
                if (event.nativeEvent.isComposing || !commands.length) return
                const step = {ArrowDown: 1, ArrowUp: -1}[event.key]
                if (step) {
                  event.preventDefault()
                  setPosition(known => {
                    const from = Math.min(known, commands.length - 1)
                    return (from + step + commands.length) % commands.length
                  })
                }
                if (event.key === 'Enter' && current) {
                  event.preventDefault()
                  run(current)
                }
              }}
              className="h-12 min-w-0 flex-1 bg-transparent text-base outline-none select-text placeholder:text-muted-foreground"
            />
          </div>
          <ScrollArea id={list} role="listbox" aria-label={copy.search.title} className="p-2">
            {groups.map(group => (
              // biome-ignore lint/a11y/useSemanticElements: a group of options
              <div
                key={group.title}
                role="group"
                aria-label={group.title}
                className="not-first:pt-2"
              >
                <div
                  aria-hidden="true"
                  className="px-2.5 py-1 text-xs font-medium text-muted-foreground"
                >
                  {group.title}
                </div>
                {group.commands.map(command => (
                  <Option
                    key={command.id}
                    id={`${list}-${command.id}`}
                    command={command}
                    search={search}
                    isCurrent={command === current}
                    onPoint={() => setPosition(commands.indexOf(command))}
                    onChoose={() => run(command)}
                    onLeave={onClose}
                  />
                ))}
              </div>
            ))}
            {commands.length ? null : (
              <p className="px-2.5 py-6 text-center text-sm text-muted-foreground">
                {copy.search.nothing}
              </p>
            )}
          </ScrollArea>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function Option({
  id,
  command: {icon, title, excerpt, detail, keys, menu},
  search,
  isCurrent,
  onPoint,
  onChoose,
  onLeave,
}: {
  id: string
  command: Command
  search: string
  isCurrent: boolean
  onPoint: () => void
  onChoose: () => void
  /** Something of its menu was chosen. */
  onLeave: () => void
}) {
  return (
    <ContextMenu items={menu ?? null} onChoose={onLeave}>
      {/* The keys are handled by the box, which keeps the focus. */}
      {/* biome-ignore lint/a11y/useKeyWithClickEvents: see above */}
      <div
        id={id}
        role="option"
        aria-selected={isCurrent}
        tabIndex={-1}
        ref={element => {
          if (isCurrent) element?.scrollIntoView({block: 'nearest'})
        }}
        // The box keeps the keyboard.
        onMouseDown={event => event.preventDefault()}
        onPointerMove={onPoint}
        onClick={onChoose}
        className="flex min-h-9 items-center gap-3 rounded-lg px-2.5 py-1.5 text-sm outline-none aria-selected:bg-accent"
      >
        <span className="flex min-w-5 shrink-0 items-center justify-center text-muted-foreground">
          {icon}
        </span>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate">
            <Found text={title} search={search} />
          </span>
          {excerpt ? (
            <span className="truncate text-xs leading-5 text-muted-foreground">
              <Found text={excerpt} search={search} />
            </span>
          ) : null}
        </span>
        {detail ? <span className="shrink-0 text-xs text-muted-foreground">{detail}</span> : null}
        {keys ? (
          <kbd className="shrink-0 font-sans text-xs text-muted-foreground">{keysText(keys)}</kbd>
        ) : null}
      </div>
    </ContextMenu>
  )
}

/** The chats where it was said, a moment after the person stops writing. */
function useMessages(workspaceId: string, search: string): ChatMatch[] {
  const [found, setFound] = useState<{search: string; matches: ChatMatch[]} | null>(null)
  const isLong = search.length >= MIN_LETTERS
  useEffect(() => {
    if (!isLong) return
    let isCurrent = true
    const timer = setTimeout(() => {
      app.searchChats(workspaceId, search).then(
        matches => isCurrent && setFound({search, matches}),
        error => console.error('Could not search the chats', error),
      )
    }, WAIT_MS)
    return () => {
      isCurrent = false
      clearTimeout(timer)
    }
  }, [workspaceId, search, isLong])
  // What was found stays while the next words are looked for.
  return isLong ? (found?.matches ?? NOTHING) : NOTHING
}

const NOTHING: ChatMatch[] = []

function useGroups(
  search: string,
  {onAddProject, onOpenSettings}: {onAddProject: () => void; onOpenSettings: () => void},
): Group[] {
  const {chats, chat, workspaces, selectChat, selectWorkspace} = useApp()
  const workspace = useWorkspace()
  const panelId = chat?.id ?? draftId(workspace.id)
  const {isOpen} = usePanel(panelId)
  const messages = useMessages(workspace.id, search)
  const files = useResults()
  return useMemo(() => {
    const {adminUrl, siteUrl} = workspace
    const actions: Command[] = [
      {
        id: 'new',
        icon: <SquarePen className="size-4" />,
        title: copy.sidebar.newChat,
        keys: '⌘N',
        run: () => selectChat(null),
      },
      ...(adminUrl
        ? [
            {
              id: 'admin',
              icon: <LayoutDashboard className="size-4" />,
              title: copy.panel.admin(workspace.name),
              menu: <LinkItems url={adminUrl} />,
              run: () => panel.openPage(panelId, adminUrl),
            },
          ]
        : []),
      ...(siteUrl
        ? [
            {
              id: 'site',
              icon: <Globe className="size-4" />,
              title: copy.panel.site(workspace.name),
              menu: <LinkItems url={siteUrl} />,
              run: () => panel.openPage(panelId, siteUrl),
            },
          ]
        : []),
      {
        id: 'files',
        icon: <Files className="size-4" />,
        title: copy.panel.seeFiles,
        keys: '⇧⌘A',
        run: () => panel.openFiles(panelId),
      },
      {
        id: 'panel',
        icon: <PanelRight className="size-4" />,
        title: isOpen ? copy.chat.hidePanel : copy.chat.showPanel,
        keys: '⌘J',
        run: () => panel.setOpen(panelId, !isOpen),
      },
      {
        id: 'add',
        icon: <Plus className="size-4" />,
        title: copy.sidebar.add,
        run: onAddProject,
      },
      {
        id: 'settings',
        icon: <Settings className="size-4" />,
        title: copy.sidebar.settings,
        keys: '⌘,',
        run: onOpenSettings,
      },
    ]
    const found = chats.filter(({title}) => matches(title, search))
    const foundFiles = (files ?? [])
      .filter(({path}) => !isFolder(path) && matches(path.slice(RESULTS.length), search))
      .slice(0, MAX_FILES)
      .map(({path, modifiedAt}) => ({
        id: path,
        icon: <FileThumbnail path={path} version={modifiedAt} size="small" />,
        title: fileName(path),
        detail: folderNames(path).join(' / ') || undefined,
        menu: <FileMenuItems paths={[path]} />,
        run: () => panel.openFiles(panelId, path),
      }))
    const groups: Group[] = [
      {
        title: copy.search.chats,
        commands: (search ? found : found.slice(0, RECENT_CHATS)).map(chat => ({
          id: chat.id,
          icon: <MessageCircle className="size-4" />,
          title: chat.title,
          detail: chat.waitingFor ? copy.sidebar.needs[chat.waitingFor] : undefined,
          menu: <ChatMenuItems chat={chat} />,
          run: () => selectChat(chat.id),
        })),
      },
      {
        title: copy.search.messages,
        commands: messages.flatMap(({chatId, itemId, excerpt}) => {
          const chat = chats.find(({id}) => id === chatId)
          if (!chat) return []
          return {
            id: itemId,
            icon: <MessageCircle className="size-4" />,
            title: chat.title,
            excerpt,
            menu: <ChatMenuItems chat={chat} />,
            run: () => {
              jumpTo({chatId, itemId, search})
              selectChat(chatId)
            },
          }
        }),
      },
      {
        title: copy.panel.files,
        commands: search ? foundFiles : [],
      },
      {title: copy.search.actions, commands: actions.filter(({title}) => matches(title, search))},
      {
        title: copy.sidebar.projects,
        commands: (workspaces ?? [])
          .filter(({id, name}) => id !== workspace.id && matches(name, search))
          .map(({id, name, logo, project}) => ({
            id,
            icon: <ProjectLogo name={name} logo={logo} size="row" />,
            title: name,
            detail: project?.provider ?? copy.project.local,
            run: () => selectWorkspace(id),
          })),
      },
    ]
    return groups.filter(({commands}) => commands.length)
  }, [
    search,
    messages,
    files,
    chats,
    workspaces,
    workspace,
    panelId,
    isOpen,
    selectChat,
    selectWorkspace,
    onAddProject,
    onOpenSettings,
  ])
}
