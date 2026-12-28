import {ChevronRight, ChevronsUpDown} from 'lucide-react'
import {
  type FormEvent,
  type ReactNode,
  type RefObject,
  useEffect,
  useId,
  useRef,
  useState,
} from 'react'
import {Button} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {Menu, MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {type AgentStatuses, CHAT_AGENTS, type ChatAgent} from '../lib/models.ts'
import {useAction} from '../lib/useAction.ts'
import type {AgentFolder, AgentStatus} from '../types/index.ts'

type Folders = Record<ChatAgent, AgentFolder[]>

async function readFolders(): Promise<Folders> {
  const [codex, claude] = await Promise.all([app.agentFolders('codex'), app.agentFolders('claude')])
  return {codex, claude}
}

/** For who has more than one session or service in this Mac: which one each assistant uses. */
export function AgentFolders({agents}: {agents: AgentStatuses}) {
  const [folders, setFolders] = useState<Folders | null>(null)
  const inUse = CHAT_AGENTS.map(agent => agents[agent].folder).join('\n')
  // biome-ignore lint/correctness/useExhaustiveDependencies: a folder that was written by hand is in the list only while it is in use.
  useEffect(() => {
    let isCurrent = true
    readFolders().then(folders => isCurrent && setFolders(folders))
    return () => {
      isCurrent = false
    }
  }, [inUse])
  if (!folders) return null
  const isChanged = CHAT_AGENTS.some(agent =>
    folders[agent].some(({path, isDefault}) => path === agents[agent].folder && !isDefault),
  )
  return (
    <Advanced isOpen={isChanged}>
      {CHAT_AGENTS.map(agent => (
        <FolderRow key={agent} agent={agent} status={agents[agent]} folders={folders[agent]} />
      ))}
    </Advanced>
  )
}

function Advanced({isOpen, children}: {isOpen: boolean; children: ReactNode}) {
  // Only how it starts: going back to the default folder doesn't close it.
  const [startsOpen] = useState(isOpen)
  return (
    <details open={startsOpen} className="group/advanced">
      <summary className="flex w-fit list-none items-center gap-1 rounded-sm text-sm text-muted-foreground hover:text-foreground">
        <ChevronRight className="size-4 group-open/advanced:rotate-90" />
        {copy.agents.advanced}
      </summary>
      <div className="flex flex-col gap-3 pt-3">
        <p className="text-sm text-pretty text-muted-foreground">{copy.agents.folderHelp}</p>
        <div className="flex flex-col divide-y divide-border/70 rounded-xl border border-border px-4">
          {children}
        </div>
      </div>
    </details>
  )
}

function FolderRow({
  agent,
  status: {folder, setup},
  folders,
}: {
  agent: ChatAgent
  status: AgentStatus
  folders: AgentFolder[]
}) {
  const [isWriting, setIsWriting] = useState(false)
  const {run, isRunning, error} = useAction()
  const row = useRef<HTMLDivElement>(null)
  const field = useRef<HTMLInputElement>(null)
  const name = copy.agents.names[agent]
  const provider = folders.find(({path}) => path === folder)?.provider
  const choose = (path: string) =>
    run(async () => {
      await app.chooseAgentFolder(agent, path)
      setIsWriting(false)
    })
  // The last row grows out of what the dialog shows.
  useEffect(() => {
    if (isWriting || error) row.current?.scrollIntoView({block: 'nearest'})
  }, [isWriting, error])

  return (
    <div ref={row} className="flex scroll-mb-6 flex-col gap-3 py-3 text-sm">
      <div className="flex items-center gap-4">
        <span className="shrink-0 font-medium">{name}</span>
        <div className="flex min-w-0 flex-1 justify-end">
          <Menu
            align="end"
            onCloseAutoFocus={event => {
              if (!field.current) return
              event.preventDefault()
              field.current.focus()
            }}
            trigger={
              <button
                type="button"
                aria-label={`${copy.agents.folderOf(name)}: ${folder}`}
                // Changing it would leave what is being done in the middle.
                disabled={isRunning || (setup !== null && setup.kind !== 'failed')}
                className="flex min-h-8 min-w-0 items-center gap-2 rounded-lg py-1 pr-1.5 pl-2.5 hover:bg-zinc-950/4 disabled:pointer-events-none data-[state=open]:bg-zinc-950/6"
              >
                <span className="flex min-w-0 flex-col items-end">
                  <span className="max-w-full truncate">{folder}</span>
                  {provider ? (
                    <span className="max-w-full truncate text-xs text-muted-foreground">
                      {copy.agents.folderProvider(provider)}
                    </span>
                  ) : null}
                </span>
                {isRunning ? (
                  <Spinner className="size-4 text-muted-foreground" />
                ) : (
                  <ChevronsUpDown className="size-4 shrink-0 text-muted-foreground" />
                )}
              </button>
            }
          >
            {folders.map(({path, isDefault, provider}) => (
              <MenuItem
                key={path}
                checked={path === folder}
                detail={
                  provider
                    ? copy.agents.folderProvider(provider)
                    : isDefault
                      ? copy.agents.defaultFolder
                      : undefined
                }
                onSelect={() => choose(path)}
              >
                {path}
              </MenuItem>
            ))}
            <MenuSeparator />
            <MenuItem onSelect={() => setIsWriting(true)}>{copy.agents.otherFolder}</MenuItem>
          </Menu>
        </div>
      </div>
      {isWriting ? (
        <PathForm
          field={field}
          isRunning={isRunning}
          onChoose={choose}
          // It also takes the error of the last path away.
          onCancel={() => run(async () => setIsWriting(false))}
        />
      ) : null}
      {error ? <ErrorNotice error={error} /> : null}
    </div>
  )
}

/** These folders are hidden in Finder, so it is easier to write the path than to look for it. */
function PathForm({
  field,
  isRunning,
  onChoose,
  onCancel,
}: {
  field: RefObject<HTMLInputElement | null>
  isRunning: boolean
  onChoose: (path: string) => void
  onCancel: () => void
}) {
  const [path, setPath] = useState('')
  const id = useId()
  const submit = (event: FormEvent) => {
    event.preventDefault()
    onChoose(path)
  }
  return (
    <form onSubmit={submit} className="flex flex-col gap-1.5">
      <label htmlFor={id} className="text-xs text-muted-foreground">
        {copy.agents.folderPath}
      </label>
      <div className="flex items-center gap-1.5">
        <input
          id={id}
          ref={field}
          type="text"
          name="path"
          autoComplete="off"
          spellCheck={false}
          placeholder="~/"
          value={path}
          onChange={event => setPath(event.target.value)}
          className="h-8 min-w-0 flex-1 rounded-lg border border-zinc-950/10 bg-card px-2.5 outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
        />
        <Button type="submit" disabled={isRunning || !path.trim()}>
          {copy.agents.useFolder}
        </Button>
        <Button variant="ghost" onClick={onCancel}>
          {copy.common.cancel}
        </Button>
      </div>
    </form>
  )
}
