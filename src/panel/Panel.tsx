import {
  ArrowLeftRight,
  ChartColumn,
  Circle,
  Ellipsis,
  File,
  Files,
  FolderOpen,
  Globe,
  Maximize2,
  Minimize2,
  Plus,
  Table2,
  X,
} from 'lucide-react'
import {type ReactNode, useEffect, useRef} from 'react'
import {IconButton} from '../components/Button.tsx'
import {ErrorBoundary} from '../components/ErrorBoundary.tsx'
import {Menu, MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {Tooltip} from '../components/Tooltip.tsx'
import {copy} from '../copy.ts'
import {FilePanel, OpenFile} from '../files/FilePanel.tsx'
import {useFileActions} from '../files/fileActions.ts'
import {useFolderDrop} from '../files/useFolderDrop.ts'
import {readAddress} from '../lib/addresses.ts'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {useMenuAction} from '../lib/menu.ts'
import {FILES, type OpenView, type PanelState, panel} from '../lib/panelStore.ts'
import {RESULTS} from '../lib/references.ts'
import {useUnseenResults} from '../lib/resultsStore.ts'
import {isWindows, UNDER_WINDOW_BUTTONS} from '../lib/system.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {LinkItems} from '../menus/LinkItems.tsx'
import {PageItems} from '../menus/PageItems.tsx'
import {CloseTabItems, PanelItems} from '../menus/PanelItems.tsx'
import {ViewItems} from '../menus/ViewItems.tsx'
import {viewDocument} from '../print/documents.tsx'
import {SiteIcon} from '../projects/SiteIcon.tsx'
import {SidebarButton} from '../sidebar/SidebarButton.tsx'
import {useSidebar} from '../sidebar/sidebarLayout.ts'
import type {BrowserTab} from '../types/index.ts'
import {BrowserView} from './BrowserView.tsx'
import {ReportView} from './ReportView.tsx'
import {useRememberPages} from './recentPages.ts'
import {StartPage} from './StartPage.tsx'
import {ComparisonTable, DataTable} from './tables.tsx'

/** The browser of a chat, with what the assistant showed and the files, each in a tab. */
export function Panel({
  chatId,
  state,
  isAssistantHere,
}: {
  chatId: string
  state: PanelState
  /** The assistant is using the browser now. */
  isAssistantHere: boolean
}) {
  const {pages, sleeping, views, active} = state
  const sidebar = useSidebar()
  // The buttons of the window are over what is at the left.
  const isUnderWindowButtons = state.isWide && !sidebar.isOpen
  const workspace = useWorkspace()
  useRememberPages(workspace.id, pages, workspace)
  const page = pages.find(({id}) => id === active)
  const open = views.find(({id}) => id === active)
  const isAsleep = sleeping.some(({id}) => id === active)
  return (
    <>
      <ContextMenu items={<PanelItems chatId={chatId} />}>
        <div
          data-tauri-drag-region
          className={`flex h-12 shrink-0 items-center gap-1 border-b border-border/70 pr-2 ${isUnderWindowButtons ? UNDER_WINDOW_BUTTONS : 'pl-2'}`}
        >
          {isUnderWindowButtons && !isWindows ? <SidebarButton /> : null}
          <FilesTab
            isSelected={active === FILES}
            onSelect={() => panel.select(chatId, FILES)}
            onSelectAgain={() => panel.openFiles(chatId)}
          />
          <div
            role="tablist"
            aria-label={copy.panel.title}
            className="flex min-w-0 shrink items-center gap-1 overflow-x-auto [scrollbar-width:none]"
          >
            {pages.map(page => (
              <Tab
                key={page.id}
                menu={page.url ? <PageItems tab={page} /> : null}
                closeMenu={<CloseTabItems chatId={chatId} id={page.id} />}
                icon={<PageIcon page={page} />}
                title={page.title || (page.url ? hostOf(page.url) : copy.browser.newTab)}
                isSelected={page.id === active}
                onSelect={() => panel.select(chatId, page.id)}
                onClose={() => panel.close(chatId, page.id)}
              />
            ))}
            {sleeping.map(({id, url, title}) => (
              <Tab
                key={id}
                menu={<LinkItems url={url} />}
                closeMenu={<CloseTabItems chatId={chatId} id={id} />}
                icon={<SiteIcon url={url} size="tab" />}
                title={title || hostOf(url)}
                isSelected={id === active}
                onSelect={() => panel.select(chatId, id)}
                onClose={() => panel.close(chatId, id)}
              />
            ))}
            {views.map(({id, view}) => (
              <Tab
                key={id}
                menu={<ViewItems view={view} />}
                closeMenu={<CloseTabItems chatId={chatId} id={id} />}
                icon={VIEW_ICONS[view.kind]}
                title={view.title}
                isSelected={id === active}
                onSelect={() => panel.select(chatId, id)}
                onClose={() => panel.close(chatId, id)}
              />
            ))}
          </div>
          <IconButton
            label={copy.panel.open}
            keys="⌘T"
            aria-pressed={active === null}
            onClick={() => panel.select(chatId, null)}
          >
            <Plus className="size-4" />
          </IconButton>
          <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
          <IconButton
            label={state.isWide ? copy.panel.narrow : copy.panel.widen}
            keys="⇧⌘J"
            onClick={() => panel.setWide(chatId, !state.isWide)}
          >
            {state.isWide ? <Minimize2 className="size-4" /> : <Maximize2 className="size-4" />}
          </IconButton>
        </div>
      </ContextMenu>
      <div role="tabpanel" className="flex min-h-0 flex-1 flex-col">
        <ErrorBoundary resetKey={active}>
          {page ? (
            <BrowserView key={page.id} tab={page} isAssistantHere={isAssistantHere} />
          ) : isAsleep && active ? (
            <Waking key={active} chatId={chatId} id={active} />
          ) : open ? (
            <ShownView key={open.id} chatId={chatId} view={open.view} />
          ) : active === FILES ? (
            <FilePanel chatId={chatId} place={state.place} cameFrom={state.cameFrom} />
          ) : (
            <StartPage
              chatId={chatId}
              hasAddress={false}
              onOpen={address => app.openTab(chatId, address)}
            />
          )}
        </ErrorBoundary>
      </div>
    </>
  )
}

/** A page of the last time that the person looks at: it loads now. */
function Waking({chatId, id}: {chatId: string; id: string}) {
  useEffect(() => {
    panel
      .wake(chatId, id)
      .catch(error => console.error('Could not open a page of the last time', error))
  }, [chatId, id])
  return (
    <div className="flex flex-1 items-center justify-center text-zinc-400">
      <Spinner className="size-5" />
    </div>
  )
}

function hostOf(url: string): string {
  return readAddress(url).host
}

/** Always the first one: what the assistant makes is one click away, with how much of it is new. */
function FilesTab({
  isSelected,
  onSelect,
  onSelectAgain,
}: {
  isSelected: boolean
  onSelect: () => void
  /** Goes back to the first folder. */
  onSelectAgain: () => void
}) {
  const newFiles = useUnseenResults().size
  // Waiting over it opens them, to let go in one of the folders.
  const {zone, isOver} = useFolderDrop(RESULTS, onSelect)
  const isNewShown = newFiles > 0 && !isSelected
  const {id: workspaceId} = useWorkspace()
  return (
    <ContextMenu
      isPart
      items={
        <MenuItem
          icon={<FolderOpen className="size-4" />}
          onSelect={() => app.revealFile(workspaceId, RESULTS)}
        >
          {copy.panel.reveal}
        </MenuItem>
      }
    >
      <span className="flex shrink-0">
        <Tooltip
          text={isNewShown ? copy.panel.newFiles(newFiles) : copy.panel.filesDetail}
          keys="⇧⌘A"
        >
          <button
            type="button"
            aria-pressed={isSelected}
            onClick={isSelected ? onSelectAgain : onSelect}
            className={`flex h-8 shrink-0 items-center gap-2 rounded-lg px-2.5 text-xs font-medium text-muted-foreground hover:bg-zinc-950/3 hover:text-foreground aria-pressed:bg-canvas aria-pressed:text-foreground ${isOver ? 'bg-primary/10 text-primary ring-2 ring-primary' : ''}`}
            {...zone}
          >
            <Files aria-hidden="true" className="size-4" />
            {copy.panel.files}
            {isNewShown ? (
              <span className="animate-enter -mr-1 flex h-4.5 min-w-4.5 items-center justify-center rounded-full bg-primary px-1.5 text-2xs font-semibold text-primary-foreground tabular-nums">
                {newFiles}
              </span>
            ) : null}
          </button>
        </Tooltip>
      </span>
    </ContextMenu>
  )
}

/** Whose page it is, or what it is doing. */
function PageIcon({page: {url, isLoading, isRecording}}: {page: BrowserTab}) {
  if (isRecording)
    return <Circle className="size-4 shrink-0 animate-pulse fill-error p-1 text-error" />
  if (isLoading) return <Spinner className="size-4 p-px text-primary" />
  if (!url) return <Globe className="size-4 shrink-0 p-px" />
  return <SiteIcon url={url} size="tab" />
}

const VIEW_ICONS: Record<OpenView['view']['kind'], ReactNode> = {
  table: <Table2 className="size-4 shrink-0 p-px" />,
  comparison: <ArrowLeftRight className="size-4 shrink-0 p-px" />,
  report: <ChartColumn className="size-4 shrink-0 p-px" />,
  file: <File className="size-4 shrink-0 p-px" />,
}

function Tab({
  menu,
  closeMenu,
  icon,
  title,
  isSelected,
  onSelect,
  onClose,
}: {
  /** What can be done with what it shows, and with the tab. */
  menu: ReactNode
  closeMenu: ReactNode
  icon: ReactNode
  title: string
  isSelected: boolean
  onSelect: () => void
  onClose: () => void
}) {
  const element = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (isSelected) element.current?.scrollIntoView({block: 'nearest', inline: 'nearest'})
  }, [isSelected])
  return (
    <ContextMenu
      items={
        <>
          {menu}
          {menu ? <MenuSeparator /> : null}
          {closeMenu}
        </>
      }
    >
      <div
        ref={element}
        className={`group relative flex h-8 w-44 min-w-22 shrink items-center rounded-lg text-xs ${isSelected ? 'bg-canvas text-foreground' : 'text-muted-foreground hover:bg-zinc-950/3 hover:text-foreground data-[state=open]:bg-zinc-950/5 data-[state=open]:text-foreground'}`}
      >
        <button
          type="button"
          role="tab"
          aria-selected={isSelected}
          title={title}
          onClick={onSelect}
          // The middle button closes a tab, as in every browser.
          onAuxClick={event => event.button === 1 && onClose()}
          className={`flex h-full min-w-0 flex-1 items-center gap-2 rounded-lg pl-2 ${isSelected ? 'pr-7' : 'pr-2 group-hover:pr-7'}`}
        >
          {icon}
          <span className="truncate">{title}</span>
        </button>
        <button
          type="button"
          aria-label={copy.panel.closeTab(title)}
          title={copy.common.close}
          onClick={onClose}
          className={`absolute right-1.5 flex size-5 items-center justify-center rounded-md hover:bg-zinc-950/8 ${isSelected ? '' : 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100'}`}
        >
          <X className="size-3" />
        </button>
      </div>
    </ContextMenu>
  )
}

export function Empty({title, body}: {title: string; body: string}) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-1 px-8 pb-16 text-center">
      <p className="text-sm font-medium">{title}</p>
      <p className="max-w-[36ch] text-sm text-pretty text-muted-foreground">{body}</p>
    </div>
  )
}

function ShownView({chatId, view}: {chatId: string; view: OpenView['view']}) {
  const {print} = useFileActions()
  useMenuAction('print', () => {
    // A file does it by itself.
    if (view.kind !== 'file') print(() => viewDocument(view))
  })
  if (view.kind === 'file') return <OpenFile chatId={chatId} path={view.path} />
  return (
    <ContextMenu items={<ViewItems view={view} />}>
      <div className="flex min-h-0 flex-1 flex-col">
        <ViewContent view={view} />
      </div>
    </ContextMenu>
  )
}

function ViewContent({view}: {view: Exclude<OpenView['view'], {kind: 'file'}>}) {
  switch (view.kind) {
    case 'table':
      return (
        <Titled view={view} detail={copy.panel.rows(view.rows.length)}>
          <DataTable {...view} />
        </Titled>
      )
    case 'comparison':
      return (
        <Titled view={view} detail={copy.panel.rows(view.rows.length)}>
          <ComparisonTable rows={view.rows} />
        </Titled>
      )
    case 'report':
      return (
        <Titled view={view}>
          <ReportView {...view} />
        </Titled>
      )
  }
}

function Titled({
  view,
  detail,
  children,
}: {
  view: Exclude<OpenView['view'], {kind: 'file'}>
  detail?: string
  children: ReactNode
}) {
  return (
    <div className="selectable flex min-h-0 flex-1 flex-col gap-4 overflow-auto px-5 pt-5">
      <div className="flex items-baseline justify-between gap-3">
        <h2 className="min-w-0 flex-1 text-base font-semibold text-balance">{view.title}</h2>
        {detail ? (
          <p className="shrink-0 text-sm text-muted-foreground tabular-nums">{detail}</p>
        ) : null}
        <Menu
          align="end"
          trigger={
            <IconButton label={copy.files.more} className="self-center">
              <Ellipsis className="size-4" />
            </IconButton>
          }
        >
          <ViewItems view={view} />
        </Menu>
      </div>
      <div className="pb-8">{children}</div>
    </div>
  )
}
