import {Check, Copy, RotateCw, ShieldCheck} from 'lucide-react'
import {type ReactNode, useEffect} from 'react'
import {AgentMark} from '../components/AgentMark.tsx'
import {Button, LinkButton} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {activationNote, CHAT_AGENTS, type ChatAgent, readyAgents} from '../lib/models.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import type {AgentStatus} from '../types/index.ts'
import {AgentFolders} from './AgentFolders.tsx'

/** The assistants, and what activating each one will do. */
export function AgentSettings() {
  const {agents, refreshAgents} = useApp()
  useEffect(() => {
    refreshAgents()
    // The person can also install one, or sign in, outside the app.
    window.addEventListener('focus', refreshAgents)
    return () => window.removeEventListener('focus', refreshAgents)
  }, [refreshAgents])
  if (!agents) return <Spinner className="size-5 text-zinc-400" />
  const hasReady = readyAgents(agents).length > 0
  return (
    <div className="flex flex-col gap-4">
      <p className="text-sm text-pretty text-muted-foreground">{copy.agents.subtitle}</p>
      <div className="flex flex-col divide-y divide-border/70 rounded-xl border border-border px-4">
        {CHAT_AGENTS.map((agent, index) => (
          <ContextMenu key={agent} items={<AgentItems status={agents[agent]} />}>
            <div>
              <Agent agent={agent} status={agents[agent]} isSuggested={!hasReady && index === 0} />
            </div>
          </ContextMenu>
        ))}
      </div>
      <p className="flex gap-2 text-xs text-pretty text-muted-foreground">
        <ShieldCheck className="h-lh w-4 shrink-0 text-muted-foreground" />
        {copy.agents.autoReview}
      </p>
      <AgentFolders agents={agents} />
    </div>
  )
}

function AgentItems({status: {account}}: {status: AgentStatus}) {
  const {refreshAgents} = useApp()
  const email = account.kind === 'signedIn' ? account.email : null
  return (
    <>
      <MenuItem icon={<RotateCw className="size-4" />} onSelect={refreshAgents}>
        {copy.menu.checkAgain}
      </MenuItem>
      {email ? (
        <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(email)}>
          {copy.menu.copyAccount}
        </MenuItem>
      ) : null}
    </>
  )
}

function Agent({
  agent,
  status,
  isSuggested,
}: {
  agent: ChatAgent
  status: AgentStatus
  isSuggested: boolean
}) {
  const {setup} = status
  const note = activationNote(agent, status)
  const isReady = note === null
  const cancel = (
    <Button variant="ghost" onClick={() => app.cancelAgentSetup(agent)}>
      {copy.common.cancel}
    </Button>
  )
  if (setup?.kind === 'failed') {
    const retry = () => {
      if (!isReady) return app.activateAgent(agent)
      // Only an update installs something when it is active.
      return setup.error.code === 'agentInstallFailed'
        ? app.updateAgent(agent)
        : app.changeAgentAccount(agent)
    }
    return (
      <Row
        agent={agent}
        status={isReady ? <Active agent={agent} status={status} /> : copy.agents.inactive}
      >
        <ErrorNotice
          error={setup.error}
          action={
            <>
              <Button onClick={retry}>{copy.common.retry}</Button>
              {cancel}
            </>
          }
        />
      </Row>
    )
  }
  if (setup) {
    const reopen = setup.kind === 'authorizing' && (
      <LinkButton className="text-xs" onClick={() => app.openWeb(setup.page)}>
        {copy.agents.openAgain}
      </LinkButton>
    )
    return (
      <Row
        agent={agent}
        status={
          <>
            <Spinner className="h-lh w-3.5" />
            {copy.agents.setup[setup.kind]}
          </>
        }
        note={reopen || note}
        action={cancel}
      />
    )
  }
  if (!isReady) {
    return (
      <Row
        agent={agent}
        status={copy.agents.inactive}
        note={note}
        action={
          <Button
            variant={isSuggested ? 'primary' : 'secondary'}
            onClick={() => app.activateAgent(agent)}
          >
            {copy.agents.activate}
          </Button>
        }
      />
    )
  }
  return (
    <Row
      agent={agent}
      status={<Active agent={agent} status={status} />}
      note={
        <>
          {versionNote(agent, status)}{' '}
          {status.update ? (
            <LinkButton className="text-xs" onClick={() => app.updateAgent(agent)}>
              {copy.agents.update}
            </LinkButton>
          ) : null}
        </>
      }
      action={
        status.account.kind === 'provider' ? null : (
          <Button onClick={() => app.changeAgentAccount(agent)}>{copy.agents.otherAccount}</Button>
        )
      }
    />
  )
}

function Active({agent, status}: {agent: ChatAgent; status: AgentStatus}) {
  return (
    <>
      <Check className="h-lh w-3.5 shrink-0 text-success-foreground" />
      <span className="min-w-0 text-pretty wrap-anywhere">{accountText(agent, status)}</span>
    </>
  )
}

function versionNote(agent: ChatAgent, {version, update}: AgentStatus): string | null {
  const {makers, versions} = copy.agents
  if (!version) return null
  if (!update) return versions.current(version)
  return update.isAutomatic
    ? versions.updatesAlone(version, update.version)
    : versions.updatesOnRequest(version, update.version, makers[agent])
}

function accountText(agent: ChatAgent, {account}: AgentStatus): string {
  switch (account.kind) {
    case 'signedIn':
      return account.email ? copy.agents.activeAs(account.email) : copy.agents.active
    case 'apiKey':
      return copy.agents.activeWithKey(copy.agents.names[agent])
    case 'provider':
      return copy.agents.activeWithProvider(account.name)
    default:
      return ''
  }
}

function Row({
  agent,
  status,
  note,
  action,
  children,
}: {
  agent: ChatAgent
  status: ReactNode
  note?: ReactNode
  action?: ReactNode
  /** Under the row, as wide as it is. */
  children?: ReactNode
}) {
  return (
    <section aria-label={copy.agents.names[agent]} className="flex flex-col gap-3 py-4">
      <div className="flex items-start gap-3">
        <AgentMark agent={agent} />
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <h3 className="text-sm font-medium">
            {copy.agents.names[agent]}{' '}
            <span className="font-normal text-muted-foreground">{copy.agents.makers[agent]}</span>
          </h3>
          {status ? (
            <p role="status" className="flex gap-1.5 text-sm text-muted-foreground">
              {status}
            </p>
          ) : null}
          {note ? (
            <div className="pt-1 text-xs text-pretty text-muted-foreground">{note}</div>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-1.5">{action}</div>
      </div>
      {children}
    </section>
  )
}
