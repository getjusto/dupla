import {Check, Plug, Plus, Trash2, Unplug} from 'lucide-react'
import {type FormEvent, useId, useState} from 'react'
import {Button, IconButton, LinkButton} from '../components/Button.tsx'
import {Dialog} from '../components/Dialog.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {readAddress} from '../lib/addresses.ts'
import {app} from '../lib/app.ts'
import {useAction} from '../lib/useAction.ts'
import type {McpAuthKind, McpServer, Workspace} from '../types/index.ts'

const AUTH_ORDER: McpAuthKind[] = ['oauth', 'bearer', 'headers', 'none']

/** Remote HTTP MCP servers attached to a workspace, from a platform or added by hand. */
export function McpSettings({workspace}: {workspace: Workspace}) {
  const [editing, setEditing] = useState<McpServer | 'new' | null>(null)
  const {run, error} = useAction()
  const provider = workspace.project?.provider

  return (
    <section className="flex flex-col gap-3">
      <div className="flex items-start justify-between gap-4">
        <div className="flex min-w-0 flex-col gap-0.5">
          <h3 className="text-sm font-medium">{copy.mcp.title}</h3>
          <p className="text-xs text-pretty text-muted-foreground">{copy.mcp.help}</p>
        </div>
        <Button onClick={() => setEditing('new')} className="shrink-0">
          <Plus className="size-3.5" />
          {copy.mcp.add}
        </Button>
      </div>

      {error ? <ErrorNotice error={error} /> : null}

      {workspace.mcpServers.length === 0 ? (
        <p className="rounded-xl border border-dashed border-border px-4 py-3 text-sm text-muted-foreground">
          {copy.mcp.empty}
        </p>
      ) : (
        <ul role="list" className="flex flex-col gap-2">
          {workspace.mcpServers.map(server => (
            <McpRow
              key={server.id}
              workspaceId={workspace.id}
              server={server}
              provider={provider}
              onEdit={() => setEditing(server)}
              onConnect={() => run(() => app.connectMcpServer(workspace.id, server.id))}
              onDisconnect={() => run(() => app.disconnectMcpServer(workspace.id, server.id))}
              onRemove={() => run(() => app.removeMcpServer(workspace.id, server.id))}
            />
          ))}
        </ul>
      )}

      {editing ? (
        <McpServerDialog
          workspaceId={workspace.id}
          server={editing === 'new' ? null : editing}
          onClose={() => setEditing(null)}
        />
      ) : null}
    </section>
  )
}

function McpRow({
  workspaceId,
  server,
  provider,
  onEdit,
  onConnect,
  onDisconnect,
  onRemove,
}: {
  workspaceId: string
  server: McpServer
  provider: string | undefined
  onEdit: () => void
  onConnect: () => void
  onDisconnect: () => void
  onRemove: () => void
}) {
  const {id, name, url, auth, isFromProject, isConnected, headerNames, setup} = server
  const isBusy = setup?.kind === 'connecting' || setup?.kind === 'authorizing'
  const host = readAddress(url).host || url

  const statusText = () => {
    if (setup?.kind === 'connecting') return copy.mcp.connecting
    if (setup?.kind === 'authorizing') return copy.mcp.authorizing
    if (auth === 'none') return copy.mcp.status.open
    if (auth === 'oauth') return isConnected ? copy.mcp.status.connected : copy.mcp.status.needsAuth
    if (auth === 'headers' && isConnected && headerNames.length) {
      return `${copy.mcp.status.configured} (${headerNames.join(', ')})`
    }
    return isConnected ? copy.mcp.status.configured : copy.mcp.status.needsCredential
  }

  return (
    <li className="flex flex-col gap-2 rounded-xl border border-border px-4 py-3 text-sm">
      <div className="flex items-center gap-3">
        <span
          className={`flex size-8 shrink-0 items-center justify-center rounded-lg ${
            isBusy
              ? 'bg-canvas text-primary'
              : isConnected
                ? 'bg-emerald-500/10 text-success-foreground'
                : 'bg-warning/12 text-warning-foreground'
          }`}
        >
          {isBusy ? (
            <Spinner className="size-4" />
          ) : isConnected ? (
            <Check className="size-4" />
          ) : auth === 'none' ? (
            <Plug className="size-4" />
          ) : (
            <Unplug className="size-4" />
          )}
        </span>
        <div className="flex min-w-0 flex-1 flex-col">
          <div className="flex items-center gap-2">
            <p className="truncate font-medium">{name}</p>
            {isFromProject && provider ? (
              <span className="shrink-0 rounded-md bg-canvas px-1.5 py-0.5 text-2xs text-muted-foreground">
                {copy.mcp.fromProject(provider)}
              </span>
            ) : null}
          </div>
          <p className="truncate text-xs text-muted-foreground">
            {host} · {statusText()}
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          {setup?.kind === 'authorizing' ? (
            <>
              <LinkButton onClick={() => app.openWeb(setup.page)}>{copy.mcp.openAgain}</LinkButton>
              <Button variant="ghost" onClick={() => app.cancelMcpSetup(workspaceId, id)}>
                {copy.common.cancel}
              </Button>
            </>
          ) : auth === 'oauth' ? (
            <>
              {isConnected ? (
                <Button variant="ghost" onClick={onDisconnect}>
                  {copy.mcp.disconnect}
                </Button>
              ) : null}
              <Button
                variant={isConnected ? undefined : 'primary'}
                disabled={isBusy}
                onClick={onConnect}
              >
                {isConnected ? copy.mcp.reconnect : copy.mcp.connect}
              </Button>
            </>
          ) : (
            <>
              {isConnected && auth !== 'none' ? (
                <Button variant="ghost" onClick={onDisconnect}>
                  {copy.mcp.disconnect}
                </Button>
              ) : null}
              {!isFromProject || auth !== 'none' ? (
                <Button variant={isConnected ? undefined : 'primary'} onClick={onEdit}>
                  {copy.mcp.edit}
                </Button>
              ) : null}
            </>
          )}
          {!isFromProject ? (
            <IconButton label={copy.mcp.remove} onClick={onRemove}>
              <Trash2 className="size-4" />
            </IconButton>
          ) : null}
        </div>
      </div>
      {setup?.kind === 'failed' ? (
        <ErrorNotice
          error={setup.error}
          action={<Button onClick={onConnect}>{copy.common.retry}</Button>}
        />
      ) : null}
    </li>
  )
}

interface HeaderDraft {
  id: string
  name: string
  value: string
}

function McpServerDialog({
  workspaceId,
  server,
  onClose,
}: {
  workspaceId: string
  server: McpServer | null
  onClose: () => void
}) {
  const isFromProject = server?.isFromProject ?? false
  const [name, setName] = useState(server?.name ?? '')
  const [url, setUrl] = useState(server?.url ?? '')
  const [auth, setAuth] = useState<McpAuthKind>(server?.auth ?? 'oauth')
  const [clientId, setClientId] = useState(server?.clientId ?? '')
  const [bearerToken, setBearerToken] = useState('')
  const [headers, setHeaders] = useState<HeaderDraft[]>(() =>
    server?.headerNames.length
      ? server.headerNames.map(header => ({id: crypto.randomUUID(), name: header, value: ''}))
      : [{id: crypto.randomUUID(), name: '', value: ''}],
  )
  const {run, isRunning, error} = useAction()
  const nameId = useId()
  const urlId = useId()
  const authId = useId()
  const clientIdInputId = useId()
  const bearerId = useId()

  const submit = (event: FormEvent) => {
    event.preventDefault()
    run(async () => {
      const filledHeaders = headers.reduce<Record<string, string>>((acc, row) => {
        const key = row.name.trim()
        const value = row.value.trim()
        if (key && value) acc[key] = value
        return acc
      }, {})
      const hasNewHeaders = Object.keys(filledHeaders).length > 0
      const saved = await app.saveMcpServer(workspaceId, {
        id: server?.id ?? null,
        name: isFromProject ? (server?.name ?? name) : name,
        url: isFromProject ? (server?.url ?? url) : url,
        auth: isFromProject ? (server?.auth ?? auth) : auth,
        clientId: auth === 'oauth' ? clientId.trim() || null : null,
        bearerToken: auth === 'bearer' && bearerToken.trim() ? bearerToken.trim() : null,
        headers: auth === 'headers' && hasNewHeaders ? filledHeaders : null,
      })
      if (saved.auth === 'oauth' && !saved.isConnected) {
        await app.connectMcpServer(workspaceId, saved.id)
      }
      onClose()
    })
  }

  const canSubmit = isFromProject
    ? (auth === 'bearer' && bearerToken.trim().length > 0) ||
      (auth === 'headers' && headers.some(row => row.name.trim() && row.value.trim()))
    : name.trim().length > 0 && url.trim().length > 0

  return (
    <Dialog
      title={server ? `${copy.mcp.edit}: ${server.name}` : copy.mcp.add}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{copy.common.cancel}</Button>
          <Button
            variant="primary"
            type="submit"
            form="mcp-server-form"
            disabled={!canSubmit || isRunning}
          >
            {auth === 'oauth' && !server?.isConnected ? copy.mcp.saveAndConnect : copy.mcp.save}
          </Button>
        </>
      }
    >
      <form id="mcp-server-form" onSubmit={submit} className="flex flex-col gap-4">
        {!isFromProject ? (
          <>
            <div className="flex flex-col gap-1.5">
              <label htmlFor={nameId} className="text-xs font-medium text-muted-foreground">
                {copy.mcp.nameLabel}
              </label>
              <input
                id={nameId}
                type="text"
                autoComplete="off"
                placeholder={copy.mcp.namePlaceholder}
                value={name}
                onChange={event => setName(event.target.value)}
                className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
              />
            </div>

            <div className="flex flex-col gap-1.5">
              <label htmlFor={urlId} className="text-xs font-medium text-muted-foreground">
                {copy.mcp.urlLabel}
              </label>
              <input
                id={urlId}
                type="text"
                autoComplete="off"
                spellCheck={false}
                placeholder={copy.mcp.urlPlaceholder}
                value={url}
                onChange={event => setUrl(event.target.value)}
                className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
              />
            </div>

            <div className="flex flex-col gap-1.5">
              <label htmlFor={authId} className="text-xs font-medium text-muted-foreground">
                {copy.mcp.authLabel}
              </label>
              <select
                id={authId}
                value={auth}
                onChange={event => setAuth(event.target.value as McpAuthKind)}
                className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none focus:border-zinc-950/25"
              >
                {AUTH_ORDER.map(kind => (
                  <option key={kind} value={kind}>
                    {copy.mcp.authKinds[kind]}
                  </option>
                ))}
              </select>
            </div>
          </>
        ) : null}

        {auth === 'oauth' && !isFromProject ? (
          <div className="flex flex-col gap-1.5">
            <label htmlFor={clientIdInputId} className="text-xs font-medium text-muted-foreground">
              {copy.mcp.clientIdLabel}
            </label>
            <input
              id={clientIdInputId}
              type="text"
              autoComplete="off"
              spellCheck={false}
              placeholder={copy.mcp.clientIdPlaceholder}
              value={clientId}
              onChange={event => setClientId(event.target.value)}
              className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
            />
          </div>
        ) : null}

        {auth === 'bearer' ? (
          <div className="flex flex-col gap-1.5">
            <label htmlFor={bearerId} className="text-xs font-medium text-muted-foreground">
              {copy.mcp.bearerLabel}
            </label>
            <input
              id={bearerId}
              type="password"
              autoComplete="off"
              spellCheck={false}
              placeholder={
                server?.isConnected ? copy.mcp.bearerSavedPlaceholder : copy.mcp.bearerPlaceholder
              }
              value={bearerToken}
              onChange={event => setBearerToken(event.target.value)}
              className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
            />
          </div>
        ) : null}

        {auth === 'headers' ? (
          <div className="flex flex-col gap-2">
            <span className="text-xs font-medium text-muted-foreground">
              {copy.mcp.headersLabel}
            </span>
            {server?.headerNames.length ? (
              <p className="text-xs text-muted-foreground">
                {copy.mcp.headersSavedHint(server.headerNames)}
              </p>
            ) : null}
            {headers.map(row => (
              <div key={row.id} className="flex items-center gap-2">
                <input
                  type="text"
                  autoComplete="off"
                  spellCheck={false}
                  placeholder={copy.mcp.headerNamePlaceholder}
                  value={row.name}
                  onChange={event =>
                    setHeaders(known =>
                      known.map(item =>
                        item.id === row.id ? {...item, name: event.target.value} : item,
                      ),
                    )
                  }
                  className="h-9 w-2/5 rounded-lg border border-zinc-950/10 bg-white px-2.5 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
                />
                <input
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  placeholder={copy.mcp.headerValuePlaceholder}
                  value={row.value}
                  onChange={event =>
                    setHeaders(known =>
                      known.map(item =>
                        item.id === row.id ? {...item, value: event.target.value} : item,
                      ),
                    )
                  }
                  className="h-9 min-w-0 flex-1 rounded-lg border border-zinc-950/10 bg-white px-2.5 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
                />
                {headers.length > 1 ? (
                  <IconButton
                    label={copy.common.delete}
                    onClick={() => setHeaders(known => known.filter(item => item.id !== row.id))}
                  >
                    <Trash2 className="size-4" />
                  </IconButton>
                ) : null}
              </div>
            ))}
            <Button
              variant="ghost"
              className="-ml-2 self-start"
              onClick={() =>
                setHeaders(known => [...known, {id: crypto.randomUUID(), name: '', value: ''}])
              }
            >
              <Plus className="size-3.5" />
              {copy.mcp.addHeader}
            </Button>
          </div>
        ) : null}

        {error ? <ErrorNotice error={error} /> : null}
      </form>
    </Dialog>
  )
}
