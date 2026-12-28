import {Check, Copy, Folder, Unplug} from 'lucide-react'
import {type FormEvent, useId, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {ConfirmDialog} from '../components/Dialog.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {useAction} from '../lib/useAction.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import {ProjectSteps} from '../projects/ProjectSteps.tsx'
import type {Workspace} from '../types/index.ts'
import {McpSettings} from './McpSettings.tsx'

/** Project details, platform connection, remote MCP servers, and removing the project. */
export function ProjectSettings({
  workspace,
  onRemoved,
}: {
  workspace: Workspace
  onRemoved: () => void
}) {
  const {forgetWorkspace, workspaces, selectWorkspace, setOpenAccess} = useApp()
  const {run, error} = useAction()
  const [isRemoving, setIsRemoving] = useState(false)

  const remove = () =>
    run(async () => {
      setOpenAccess(await app.removeWorkspace(workspace.id))
      forgetWorkspace(workspace.id)
      onRemoved()
      const next = workspaces?.find(({id}) => id !== workspace.id)
      if (next) await selectWorkspace(next.id)
    })

  return (
    <div className="flex flex-1 flex-col gap-6">
      {workspace.project ? (
        <PlatformSection workspace={workspace} />
      ) : (
        <LocalProjectSection workspace={workspace} />
      )}
      <McpSettings workspace={workspace} />
      <section className="mt-auto flex flex-col gap-3 border-t border-border/70 pt-4">
        {error ? <ErrorNotice error={error} /> : null}
        <Button
          variant="ghost"
          className="-ml-2.5 self-start text-error-foreground! hover:bg-error/8!"
          onClick={() => setIsRemoving(true)}
        >
          {copy.settings.remove}
        </Button>
      </section>
      {isRemoving ? (
        <ConfirmDialog
          title={copy.settings.removeTitle(workspace.name)}
          body={copy.settings.removeBody}
          action={copy.settings.remove}
          onConfirm={remove}
          onClose={() => setIsRemoving(false)}
        />
      ) : null}
    </div>
  )
}

/** Local (offline) project details: editable name and optional browser URLs. */
function LocalProjectSection({workspace}: {workspace: Workspace}) {
  const {updateWorkspace} = useApp()
  const [name, setName] = useState(workspace.name)
  const [adminUrl, setAdminUrl] = useState(workspace.adminUrl ?? '')
  const [siteUrl, setSiteUrl] = useState(workspace.siteUrl ?? '')
  const [isSaved, setIsSaved] = useState(false)
  const {run, isRunning, error} = useAction()
  const nameId = useId()
  const adminId = useId()
  const siteId = useId()

  const isDirty =
    name.trim() !== workspace.name ||
    adminUrl.trim() !== (workspace.adminUrl ?? '') ||
    siteUrl.trim() !== (workspace.siteUrl ?? '')

  const save = (event: FormEvent) => {
    event.preventDefault()
    setIsSaved(false)
    run(async () => {
      const updated = await app.updateLocalProject(workspace.id, {
        name,
        adminUrl: adminUrl.trim() || null,
        siteUrl: siteUrl.trim() || null,
      })
      updateWorkspace(updated)
      setName(updated.name)
      setAdminUrl(updated.adminUrl ?? '')
      setSiteUrl(updated.siteUrl ?? '')
      setIsSaved(true)
    })
  }

  return (
    <form
      onSubmit={save}
      className="flex flex-col gap-4 rounded-xl border border-border p-4 text-sm"
    >
      <div className="flex items-center gap-3">
        <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-canvas text-muted-foreground">
          <Folder className="size-4" />
        </span>
        <div className="flex min-w-0 flex-1 flex-col">
          <p className="font-medium">{copy.project.local}</p>
          <p className="text-xs text-muted-foreground">{copy.project.localBody}</p>
        </div>
      </div>

      <div className="flex flex-col gap-3">
        <div className="flex flex-col gap-1">
          <label htmlFor={nameId} className="text-xs font-medium text-muted-foreground">
            {copy.project.nameLabel}
          </label>
          <input
            id={nameId}
            type="text"
            autoComplete="off"
            value={name}
            onChange={event => {
              setName(event.target.value)
              setIsSaved(false)
            }}
            className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none select-text focus:border-zinc-950/25"
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div className="flex flex-col gap-1">
            <label htmlFor={adminId} className="text-xs font-medium text-muted-foreground">
              {copy.project.adminUrlLabel}
            </label>
            <input
              id={adminId}
              type="text"
              autoComplete="off"
              spellCheck={false}
              placeholder={copy.project.urlPlaceholder}
              value={adminUrl}
              onChange={event => {
                setAdminUrl(event.target.value)
                setIsSaved(false)
              }}
              className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
            />
          </div>
          <div className="flex flex-col gap-1">
            <label htmlFor={siteId} className="text-xs font-medium text-muted-foreground">
              {copy.project.siteUrlLabel}
            </label>
            <input
              id={siteId}
              type="text"
              autoComplete="off"
              spellCheck={false}
              placeholder={copy.project.urlPlaceholder}
              value={siteUrl}
              onChange={event => {
                setSiteUrl(event.target.value)
                setIsSaved(false)
              }}
              className="h-9 rounded-lg border border-zinc-950/10 bg-white px-3 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
            />
          </div>
        </div>
      </div>

      {error ? <ErrorNotice error={error} /> : null}

      <div className="flex items-center justify-between gap-3">
        <span className="text-xs text-muted-foreground">{isSaved ? copy.project.saved : null}</span>
        <Button variant="primary" type="submit" disabled={!name.trim() || !isDirty || isRunning}>
          {copy.project.save}
        </Button>
      </div>
    </form>
  )
}

/** Whether a platform project is connected, and the program that does it (if any). */
function PlatformSection({workspace: {id, project}}: {workspace: Workspace}) {
  if (!project) return null
  const {
    provider,
    account,
    isConnected,
    canChangeAccount,
    setup,
    command,
    package: source,
    url,
  } = project
  const connect = () => app.connectProject(id)
  const facts: [string, string, string | null][] = [
    ...(command
      ? ([[copy.settings.program, command, source]] as [string, string, string | null][])
      : []),
    [copy.settings.address, new URL(url).host, null],
  ]

  return (
    <section className="flex flex-col gap-3">
      {setup?.kind === 'failed' ? (
        <ErrorNotice
          error={setup.error}
          action={<Button onClick={connect}>{copy.common.retry}</Button>}
        />
      ) : (
        <div className="flex flex-col rounded-xl border border-border px-4 text-sm">
          {setup ? (
            <div className="py-4">
              <ProjectSteps project={project} setup={setup} />
            </div>
          ) : (
            <div className="flex items-center gap-3 py-3.5">
              <span
                className={`flex size-8 shrink-0 items-center justify-center rounded-lg ${isConnected ? 'bg-emerald-500/10 text-success-foreground' : 'bg-warning/12 text-warning-foreground'}`}
              >
                {isConnected ? <Check className="size-4" /> : <Unplug className="size-4" />}
              </span>
              <div className="flex min-w-0 flex-1 flex-col">
                <p className="font-medium">
                  {!command
                    ? copy.project.platformReady(provider)
                    : isConnected
                      ? copy.project.connected(provider)
                      : copy.project.disconnected(provider)}
                </p>
                {command && isConnected && account ? (
                  <p className="selectable truncate text-muted-foreground">{account}</p>
                ) : null}
              </div>
              {command && !isConnected ? (
                <Button variant="primary" onClick={connect}>
                  {copy.project.connect}
                </Button>
              ) : command && canChangeAccount ? (
                <Button onClick={() => app.changeProjectAccount(id)}>
                  {copy.agents.otherAccount}
                </Button>
              ) : null}
            </div>
          )}
          {facts.map(([name, value, detail]) => (
            <ContextMenu
              key={name}
              items={
                <MenuItem
                  icon={<Copy className="size-4" />}
                  detail={detail ?? value}
                  onSelect={() => copyText(detail ?? value)}
                >
                  {copy.files.copy}
                </MenuItem>
              }
            >
              <dl className="flex items-baseline justify-between gap-6 border-t border-border/70 py-2.5">
                <dt className="shrink-0 text-muted-foreground">{name}</dt>
                <dd className="selectable min-w-0 text-right wrap-anywhere">
                  {value}
                  {detail ? (
                    <span className="block text-xs text-muted-foreground">{detail}</span>
                  ) : null}
                </dd>
              </dl>
            </ContextMenu>
          ))}
        </div>
      )}
      <p className="text-xs text-pretty text-muted-foreground">{copy.settings.updates}</p>
    </section>
  )
}
