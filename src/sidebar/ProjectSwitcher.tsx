import {ChevronsUpDown, Plus} from 'lucide-react'
import {Menu, MenuItem, MenuLabel, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useApp, useWorkspace} from '../lib/appState.ts'
import {ProjectLogo} from '../projects/ProjectLogo.tsx'
import type {Workspace} from '../types/index.ts'

/** The projects that ⌘1 to ⌘9 open. */
export const MAX_PROJECT_KEYS = 9

function countOf(chats: ReadonlyMap<string, string>, workspaceId: string): number {
  return [...chats.values()].filter(owner => owner === workspaceId).length
}

/** The project of the window, and the way to the others. */
export function ProjectSwitcher({onAdd}: {onAdd: () => void}) {
  const {workspaces, waitingChats, unreadChats, selectWorkspace} = useApp()
  const workspace = useWorkspace()
  const others = (workspaces ?? []).filter(({id}) => id !== workspace.id)
  const areOthersWaiting = others.some(({id}) => countOf(waitingChats, id) > 0)
  const areOthersUnread = others.some(({id}) => countOf(unreadChats, id) > 0)
  return (
    <Menu
      trigger={
        <button
          type="button"
          className="flex items-center gap-2.5 rounded-lg p-1.5 text-left hover:bg-zinc-950/4 data-[state=open]:bg-zinc-950/6"
        >
          <ProjectLogo name={workspace.name} logo={workspace.logo} />
          <div className="flex min-w-0 flex-1 flex-col">
            <div className="truncate text-sm font-medium">{workspace.name}</div>
            <Connection workspace={workspace} />
          </div>
          {areOthersWaiting || areOthersUnread ? (
            <span
              role="img"
              aria-label={copy.sidebar.newInOthers}
              title={copy.sidebar.newInOthers}
              className={`size-2 shrink-0 rounded-full ${areOthersWaiting ? 'bg-warning' : 'bg-primary'}`}
            />
          ) : null}
          <ChevronsUpDown className="size-4 shrink-0 text-muted-foreground" />
        </button>
      }
    >
      <MenuLabel>{copy.sidebar.projects}</MenuLabel>
      {(workspaces ?? []).map((item, index) => {
        const waiting = countOf(waitingChats, item.id)
        const unread = countOf(unreadChats, item.id)
        return (
          <MenuItem
            key={item.id}
            icon={<ProjectLogo name={item.name} logo={item.logo} size="row" />}
            detail={
              waiting
                ? copy.sidebar.waitingCount(waiting)
                : unread
                  ? copy.sidebar.unreadCount(unread)
                  : undefined
            }
            isDetailImportant={waiting > 0}
            keys={index < MAX_PROJECT_KEYS ? `⌘${index + 1}` : undefined}
            checked={item.id === workspace.id}
            onSelect={() => selectWorkspace(item.id)}
          >
            {item.name}
          </MenuItem>
        )
      })}
      <MenuSeparator />
      <MenuItem
        icon={
          <span className="flex size-5 items-center justify-center">
            <Plus className="size-4" />
          </span>
        }
        onSelect={onAdd}
      >
        {copy.sidebar.add}
      </MenuItem>
    </Menu>
  )
}

/** The platform of the project, local status, or what is wrong with its connection. */
function Connection({workspace: {project, mcpServers}}: {workspace: Workspace}) {
  if (!project) {
    const connected = mcpServers.filter(({isConnected}) => isConnected).length
    return (
      <div className="truncate text-xs text-muted-foreground">
        {connected > 0 ? `${copy.project.local} · ${connected} MCP` : copy.project.local}
      </div>
    )
  }
  const isConnecting = project.setup && project.setup.kind !== 'failed'
  const isWrong = Boolean(project.command) && !project.isConnected && !isConnecting
  return (
    <div
      className={`truncate text-xs ${isWrong ? 'text-warning-foreground' : 'text-muted-foreground'}`}
    >
      {isConnecting
        ? copy.sidebar.connecting
        : isWrong
          ? copy.sidebar.disconnected
          : project.provider}
    </div>
  )
}
