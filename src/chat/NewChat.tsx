import {ArrowUp, ArrowUpLeft, Copy, SquareTerminal, Trash2} from 'lucide-react'
import {type ReactNode, useEffect, useState} from 'react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useApp, useWorkspace} from '../lib/appState.ts'
import {
  availableChoice,
  defaultChoice,
  lastChoice,
  type ModelLists,
  readyAgents,
  rememberChoice,
} from '../lib/models.ts'
import {notify} from '../lib/notices.ts'
import {draftId} from '../lib/panelStore.ts'
import {withFileNames} from '../lib/references.ts'
import {requests, requestTitle, useRequests} from '../lib/requests.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import {ProjectLogo} from '../projects/ProjectLogo.tsx'
import {AgentSettings} from '../settings/AgentSettings.tsx'
import type {ModelChoice} from '../types/index.ts'
import {Composer} from './Composer.tsx'
import {ModelPicker} from './ModelPicker.tsx'

export function NewChat({
  lists,
  onStart,
  onError,
  onSetUpAgent,
  notice,
}: {
  lists: ModelLists
  /** Without `message`, the person writes in the terminal. */
  onStart: (choice: ModelChoice, message: string | null) => Promise<boolean>
  onError: (error: unknown) => void
  onSetUpAgent: () => void
  notice: ReactNode
}) {
  const {agents} = useApp()
  const workspace = useWorkspace()
  /** `undefined` while loading, `null` when the person never chose. */
  const [preferred, setPreferred] = useState<ModelChoice | null | undefined>(undefined)
  /** Fills the composer. A new object each time, so the same idea can be chosen again. */
  const [idea, setIdea] = useState<{text: string} | null>(null)

  useEffect(() => {
    lastChoice().then(setPreferred)
  }, [])

  const ready = agents ? readyAgents(agents) : []
  const [first] = ready
  const isPreferredReady = preferred && ready.some(agent => agent === preferred.agent)
  const start = isPreferredReady ? preferred : first ? defaultChoice(first) : null
  const choice = start && availableChoice(start, lists)
  const isLoading = !agents || preferred === undefined
  const canUseTerminal = ready.includes('claude')
  const starters = workspace.project?.starters ?? []
  const frequent = useRequests(workspace.id)
  const openTerminal = () => onStart(defaultChoice('claudeTerminal'), null)

  if (isLoading) return null
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-4 pb-4">
      <div className="mx-auto flex w-full max-w-160 flex-1 flex-col justify-center gap-5 pb-8">
        {choice ? (
          <div className="flex flex-col items-center gap-4 pb-1">
            <ProjectLogo name={workspace.name} logo={workspace.logo} size="card" />
            <h2 className="text-center text-2xl font-semibold tracking-tight text-balance">
              {copy.chat.emptyTitle(workspace.name)}
            </h2>
          </div>
        ) : null}
        {notice}
        {!choice ? (
          <>
            <h2 className="text-center text-2xl font-semibold tracking-tight text-balance">
              {copy.agents.title}
            </h2>
            <AgentSettings />
          </>
        ) : (
          <>
            <Composer
              chatId={draftId(workspace.id)}
              idea={idea}
              picker={
                <ModelPicker
                  choice={choice}
                  lists={lists}
                  onChoose={choice => {
                    setPreferred(choice)
                    rememberChoice(choice)
                  }}
                  onSetUp={onSetUpAgent}
                />
              }
              onSend={message => onStart(choice, message)}
              onError={onError}
            />
            {frequent.length ? (
              <RequestList title={copy.requests.title}>
                {frequent.map(({id, text}) => (
                  <RequestRow
                    key={id}
                    title={requestTitle(text)}
                    text={text}
                    onSend={() => onStart(choice, text)}
                    onUse={() => setIdea({text})}
                    onRemove={() => {
                      const undo = requests.remove(workspace.id, id)
                      notify({
                        text: copy.requests.removed,
                        action: {label: copy.common.undo, run: undo},
                      })
                    }}
                  />
                ))}
              </RequestList>
            ) : null}
            {starters.length ? (
              <RequestList title={copy.chat.ideas} isTitleShown={frequent.length > 0}>
                {starters.map(({title, prompt}) => (
                  <RequestRow
                    key={title}
                    title={title}
                    text={prompt}
                    onSend={() => onStart(choice, prompt)}
                    onUse={() => setIdea({text: prompt})}
                  />
                ))}
              </RequestList>
            ) : null}
          </>
        )}
      </div>
      {choice && canUseTerminal ? (
        <button
          type="button"
          onClick={openTerminal}
          className="flex h-7 items-center gap-1.5 self-center rounded-lg px-2 text-xs text-muted-foreground hover:bg-canvas hover:text-foreground"
        >
          <SquareTerminal className="size-3.5" />
          {copy.chat.openTerminal}
        </button>
      ) : null}
    </div>
  )
}

/** Requests that are already written, under the message box. */
function RequestList({
  title,
  isTitleShown = true,
  children,
}: {
  title: string
  isTitleShown?: boolean
  children: ReactNode
}) {
  return (
    <section>
      <h3 className={isTitleShown ? 'px-3 pb-1 text-xs text-muted-foreground' : 'sr-only'}>
        {title}
      </h3>
      <ul role="list" className="flex flex-col">
        {children}
      </ul>
    </section>
  )
}

function RequestRow({
  title,
  text,
  onSend,
  onUse,
  onRemove,
}: {
  title: string
  text: string
  onSend: () => void
  /** Leaves it in the message box. */
  onUse: () => void
  /** Only the ones the person keeps can go away. */
  onRemove?: () => void
}) {
  const plain = withFileNames(text).replaceAll(/\s+/g, ' ')
  return (
    <li className="border-b border-border/60 last:border-0">
      <ContextMenu
        items={
          <>
            <MenuItem icon={<ArrowUp className="size-4" />} onSelect={onSend}>
              {copy.menu.sendIdea}
            </MenuItem>
            <MenuItem icon={<ArrowUpLeft className="size-4" />} onSelect={onUse}>
              {copy.menu.useIdea}
            </MenuItem>
            <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(plain)}>
              {copy.files.copy}
            </MenuItem>
            {onRemove ? (
              <>
                <MenuSeparator />
                <MenuItem icon={<Trash2 className="size-4" />} isDestructive onSelect={onRemove}>
                  {copy.requests.remove}
                </MenuItem>
              </>
            ) : null}
          </>
        }
      >
        <button
          type="button"
          onClick={onUse}
          className="group flex w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left text-sm hover:bg-canvas data-[state=open]:bg-canvas"
        >
          <span className="flex min-w-0 flex-1 flex-col">
            <span className="truncate">{title}</span>
            {plain === title ? null : (
              <span className="truncate text-xs text-muted-foreground">{plain}</span>
            )}
          </span>
          <ArrowUpLeft className="size-4 shrink-0 text-muted-foreground opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100" />
        </button>
      </ContextMenu>
    </li>
  )
}
