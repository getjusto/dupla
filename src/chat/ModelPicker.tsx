import {ChevronDown, Settings2} from 'lucide-react'
import {Popover} from 'radix-ui'
import {useRef, useState} from 'react'
import {Button, IconButton, LinkButton} from '../components/Button.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {useMenuAction} from '../lib/menu.ts'
import {
  activationNote,
  CHAT_AGENTS,
  type ChatAgent,
  chosenModel,
  defaultChoice,
  type ModelLists,
  readyAgents,
} from '../lib/models.ts'
import type {AgentModel, ModelChoice} from '../types/index.ts'
import {EffortSlider, effortName} from './EffortSlider.tsx'

/** The assistants list the newest first. The rest are one click away, except the chosen one. */
const NEWEST_MODELS = 4

interface ModelPickerProps {
  choice: ModelChoice
  lists: ModelLists
  /** The assistant can't change while it works; its model can. */
  isAgentLocked?: boolean
  onChoose: (choice: ModelChoice) => void
  onSetUp: () => void
}

/** Who answers, with which model and how much it reasons. */
export function ModelPicker({onSetUp, ...props}: ModelPickerProps) {
  const {choice, lists} = props
  const [isOpen, setIsOpen] = useState(false)
  const card = useRef<HTMLDivElement>(null)
  const model = chosenModel(choice, lists)
  const effort = choice.effort ?? model?.defaultEffort

  useMenuAction('chooseModel', () => setIsOpen(known => !known))

  return (
    <Popover.Root open={isOpen} onOpenChange={setIsOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          title={copy.models.choose}
          className="inline-flex h-8 max-w-64 min-w-0 items-center gap-1.5 rounded-full bg-canvas pr-2.5 pl-3 text-sm hover:bg-zinc-200/80 data-[state=open]:bg-zinc-200/80"
        >
          <span className="truncate font-medium">
            {model?.name ?? copy.models.agents[choice.agent]}
          </span>
          {effort ? (
            <span className="shrink-0 text-muted-foreground">{effortName(effort)}</span>
          ) : null}
          <ChevronDown className="size-3.5 shrink-0 text-muted-foreground" />
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          ref={card}
          side="top"
          align="end"
          sideOffset={8}
          collisionPadding={12}
          aria-label={copy.models.choose}
          onOpenAutoFocus={event => {
            // The arrows change the model right away.
            const chosen = card.current?.querySelector<HTMLElement>('[name=model]:checked')
            if (!chosen) return
            event.preventDefault()
            chosen.focus()
          }}
          onKeyDown={event => {
            if (event.key === 'Enter' && event.target instanceof HTMLInputElement) setIsOpen(false)
          }}
          className="animate-enter z-50 w-80 rounded-2xl bg-popover shadow-popup ring-1 ring-zinc-950/10 outline-none"
        >
          <Options
            {...props}
            onSetUp={() => {
              setIsOpen(false)
              onSetUp()
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  )
}

function Options({choice, lists, isAgentLocked = false, onChoose, onSetUp}: ModelPickerProps) {
  const {agents} = useApp()
  const ready = agents ? readyAgents(agents) : []
  const current: ChatAgent = choice.agent === 'claudeTerminal' ? 'codex' : choice.agent
  /**
   * Whose models are listed. Looking at them doesn't change the assistant: a chat that changes
   * loses the conversation the other one kept.
   */
  const [shown, setShown] = useState(current)
  const [showsAll, setShowsAll] = useState(false)
  const chosen = chosenModel(choice, lists)

  const choose = (model: AgentModel) => {
    const keepsEffort = choice.effort !== null && model.efforts.includes(choice.effort)
    onChoose({agent: shown, model: model.id, effort: keepsEffort ? choice.effort : null})
  }

  return (
    // It grows from the message box up: with one height, the tabs stay under the pointer.
    <div className="flex max-h-(--radix-popover-content-available-height) min-h-[min(--spacing(88),var(--radix-popover-content-available-height))] flex-col gap-1.5 p-1.5">
      <div className="flex shrink-0 items-center justify-between gap-2">
        <div
          role="radiogroup"
          aria-label={copy.models.agent}
          className="flex rounded-lg bg-canvas p-0.5"
        >
          {CHAT_AGENTS.map(agent => (
            <label
              key={agent}
              title={isAgentLocked && agent !== current ? copy.models.agentLocked : undefined}
              className="relative rounded-md px-3 py-1 text-sm text-muted-foreground not-has-disabled:hover:text-foreground has-checked:bg-card has-checked:font-medium has-checked:text-foreground has-checked:shadow-card has-disabled:opacity-50 has-focus-visible:outline-2 has-focus-visible:outline-primary"
            >
              <input
                type="radio"
                name="agent"
                checked={agent === shown}
                disabled={isAgentLocked && agent !== current}
                onChange={() => {
                  setShown(agent)
                  setShowsAll(false)
                }}
                className="absolute inset-0 appearance-none outline-none"
              />
              {copy.models.agents[agent]}
            </label>
          ))}
        </div>
        <IconButton label={copy.models.setUp} onClick={onSetUp}>
          <Settings2 className="size-4" />
        </IconButton>
      </div>
      {ready.includes(shown) ? (
        <Models
          key={shown}
          models={lists[shown]}
          chosenId={shown === current ? chosen?.id : undefined}
          showsAll={showsAll}
          onShowAll={setShowsAll}
          onChoose={choose}
          onUseDefault={() => onChoose(defaultChoice(shown))}
        />
      ) : (
        <div className="flex flex-col items-start gap-3 px-2.5 py-2">
          <p className="text-sm text-pretty text-muted-foreground">
            {copy.models.inactive(copy.agents.names[shown])}{' '}
            {agents && activationNote(shown, agents[shown])}
          </p>
          <Button
            onClick={() => {
              app.activateAgent(shown)
              onSetUp()
            }}
          >
            {copy.agents.activate}
          </Button>
        </div>
      )}
      {shown === current && !showsAll && chosen && chosen.efforts.length > 1 ? (
        <div className="mt-auto shrink-0">
          <EffortSlider
            key={`${current}/${chosen.id}`}
            levels={chosen.efforts}
            initial={choice.effort ?? chosen.defaultEffort}
            onChoose={effort => onChoose({...choice, effort})}
          />
        </div>
      ) : null}
    </div>
  )
}

function Models({
  models,
  chosenId,
  showsAll,
  onShowAll,
  onChoose,
  onUseDefault,
}: {
  /** Without them they are loading. Empty, the list couldn't be read. */
  models: AgentModel[] | undefined
  /** Nothing when the chat uses another assistant. */
  chosenId: string | undefined
  /** The whole list takes the place of the effort. */
  showsAll: boolean
  onShowAll: (showsAll: boolean) => void
  onChoose: (model: AgentModel) => void
  onUseDefault: () => void
}) {
  const usesPointer = useRef(false)
  if (!models) {
    return (
      <div className="flex justify-center py-8 text-muted-foreground">
        <Spinner />
      </div>
    )
  }
  if (!models.length) {
    // The assistant still has a model of its own.
    return (
      <LinkButton onClick={onUseDefault} className="self-start px-2.5 py-2">
        {copy.models.defaultModel}
      </LinkButton>
    )
  }
  // Hiding a single one would take the same room as the button.
  const canFold = models.length > NEWEST_MODELS + 1
  const newest = models.slice(0, NEWEST_MODELS)
  const chosen = models.find(({id}) => id === chosenId)
  const folded =
    chosen && !newest.includes(chosen) ? [...newest.slice(0, NEWEST_MODELS - 1), chosen] : newest
  const visible = showsAll || !canFold ? models : folded
  return (
    <div className="flex min-h-0 flex-col">
      <div
        role="radiogroup"
        aria-label={copy.models.choose}
        onPointerDown={() => {
          usesPointer.current = true
        }}
        onKeyDown={() => {
          usesPointer.current = false
        }}
        className="flex max-h-72 min-h-0 flex-col overflow-y-auto"
      >
        {visible.map(model => (
          <label
            key={model.id}
            title={model.description ?? undefined}
            className="flex h-9 shrink-0 items-center gap-2.5 rounded-lg px-2.5 text-sm hover:bg-canvas has-checked:font-medium"
          >
            <input
              type="radio"
              name="model"
              checked={model.id === chosenId}
              onChange={() => {
                onChoose(model)
                // With the arrows, each step is a choice: the list stays for the next one.
                if (usesPointer.current) onShowAll(false)
              }}
              className="size-4 shrink-0 appearance-none rounded-full border border-zinc-950/25 bg-card checked:border-5 checked:border-primary focus-visible:outline-offset-2"
            />
            <span className="min-w-0 flex-1 truncate">{model.name}</span>
            {model.isDefault ? (
              <span className="shrink-0 font-normal text-muted-foreground">
                {copy.models.default}
              </span>
            ) : null}
          </label>
        ))}
      </div>
      {canFold ? (
        <button
          type="button"
          aria-expanded={showsAll}
          onClick={() => onShowAll(!showsAll)}
          className="flex h-8 shrink-0 items-center gap-2.5 rounded-lg px-2.5 text-left text-sm text-muted-foreground hover:bg-canvas hover:text-foreground"
        >
          <span className="flex w-4 justify-center">
            <ChevronDown className={`size-3.5 ${showsAll ? 'rotate-180' : ''}`} />
          </span>
          {showsAll ? copy.models.fewerModels : copy.models.moreModels}
        </button>
      ) : null}
    </div>
  )
}
