/** The models of each assistant, and the one the person used last. */
import {useEffect, useState} from 'react'
import {copy} from '../copy.ts'
import type {AgentKind, AgentModel, AgentStatus, ModelChoice} from '../types/index.ts'
import {app} from './app.ts'

/** The assistants that answer in the app's own chat. */
export type ChatAgent = Exclude<AgentKind, 'claudeTerminal'>

export const CHAT_AGENTS: ChatAgent[] = ['codex', 'claude']

export type AgentStatuses = Record<ChatAgent, AgentStatus>

export type ModelLists = Partial<Record<ChatAgent, AgentModel[]>>

const CHOICE_PREFERENCE = 'modelChoice'

/** Some models start with less, which falls short for a design or a menu. */
const LEAST_INITIAL_EFFORT = 'medium'

/** The assistants that can answer now. */
export function readyAgents(statuses: AgentStatuses): ChatAgent[] {
  return CHAT_AGENTS.filter(agent => activationNote(agent, statuses[agent]) === null)
}

/** What activating the assistant will do. `null` when it can already answer. */
export function activationNote(agent: ChatAgent, status: AgentStatus): string | null {
  const {version, isOutdated, account} = status
  const {names, makers, notes} = copy.agents
  if (version === null) return notes.install(names[agent], makers[agent])
  if (isOutdated) return notes.update(names[agent], makers[agent])
  if (account.kind === 'none') return notes.authorize(names[agent], makers[agent])
  if (account.kind === 'expired') return notes.expired(names[agent], makers[agent])
  return null
}

const USAGE_PAGES: Record<ChatAgent, string> = {
  codex: 'https://chatgpt.com/settings/usage',
  claude: 'https://claude.ai/settings/usage',
}

/** Where the person sees the limits of their account, when it has them. */
export function usagePage(statuses: AgentStatuses, agent: AgentKind): string | undefined {
  if (agent === 'claudeTerminal' || statuses[agent].account.kind !== 'signedIn') return undefined
  return USAGE_PAGES[agent]
}

/** Lists already read, by what can change them: reading one starts a program. */
const known = new Map<string, Promise<AgentModel[]>>()

/** The models of the assistants that can answer. One that isn't here yet is loading. */
export function useModels(statuses: AgentStatuses | null): ModelLists {
  const [lists, setLists] = useState<ModelLists>({})
  useEffect(() => {
    if (!statuses) return
    let isCurrent = true
    const ready = readyAgents(statuses)
    setLists(lists =>
      Object.fromEntries(
        Object.entries(lists).filter(([agent]) => ready.some(kind => kind === agent)),
      ),
    )
    for (const agent of ready) {
      // Each account can have its own models, and a new version can bring more.
      const {version, folder, account} = statuses[agent]
      const key = JSON.stringify([agent, version, folder, account])
      const list = known.get(key) ?? app.agentModels(agent)
      known.set(key, list)
      list.then(
        models => isCurrent && setLists(lists => ({...lists, [agent]: models})),
        // Without the list, the assistant's default still works.
        () => {
          known.delete(key)
          if (isCurrent) setLists(lists => ({...lists, [agent]: []}))
        },
      )
    }
    return () => {
      isCurrent = false
    }
  }, [statuses])
  return lists
}

export function defaultChoice(agent: AgentKind): ModelChoice {
  return {agent, model: null, effort: null}
}

/**
 * `choice` with a model that is there (each service has its own) and enough effort to start.
 * The same object when nothing changes.
 */
export function availableChoice(choice: ModelChoice, lists: ModelLists): ModelChoice {
  if (choice.agent === 'claudeTerminal') return choice
  const models = lists[choice.agent]
  const isMissing = choice.model && models?.length && !models.some(({id}) => id === choice.model)
  const available = isMissing ? defaultChoice(choice.agent) : choice
  const model = chosenModel(available, lists)
  if (available.effort || !model?.defaultEffort) return available
  const {efforts, defaultEffort} = model
  const startsLow = efforts.indexOf(defaultEffort) < efforts.indexOf(LEAST_INITIAL_EFFORT)
  return startsLow
    ? {agent: available.agent, model: available.model, effort: LEAST_INITIAL_EFFORT}
    : available
}

/** The model of a choice. Without one, the default of its assistant. */
export function chosenModel(choice: ModelChoice, lists: ModelLists): AgentModel | undefined {
  const models = choice.agent === 'claudeTerminal' ? undefined : lists[choice.agent]
  return choice.model
    ? models?.find(({id}) => id === choice.model)
    : (models?.find(({isDefault}) => isDefault) ?? models?.[0])
}

/** The last choice of the person, for the next chat. `undefined` while loading. */
export async function lastChoice(): Promise<ModelChoice | null> {
  const stored = await app.preference(CHOICE_PREFERENCE)
  try {
    const choice = stored ? (JSON.parse(stored) as ModelChoice) : null
    return choice && ['codex', 'claude'].includes(choice.agent) ? choice : null
  } catch {
    return null
  }
}

export function rememberChoice(choice: ModelChoice) {
  app.setPreference(CHOICE_PREFERENCE, JSON.stringify(choice))
}
