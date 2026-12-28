import {ShieldCheck} from 'lucide-react'
import {useEffect, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {Dialog} from '../components/Dialog.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {useAction} from '../lib/useAction.ts'
import type {InstallLink, Project, ProjectPreview} from '../types/index.ts'
import {ProjectLogo} from './ProjectLogo.tsx'
import {ProjectSteps} from './ProjectSteps.tsx'

/** Long enough to see that it ended well. */
const DONE_MILLISECONDS = 900

/**
 * What a link proposes and, once the person accepts, how it goes. A project that is already here
 * just opens.
 */
export function AddProject({
  link,
  onOpen,
  onClose,
}: {
  link: InstallLink
  /** `admin` is a page to show besides: the link signs the person in to it. */
  onOpen: (workspaceId: string, admin?: string | null) => void
  onClose: () => void
}) {
  const {workspaces, updateWorkspace} = useApp()
  const [preview, setPreview] = useState<ProjectPreview | null>(null)
  const [workspaceId, setWorkspaceId] = useState<string | null>(null)
  const {run, isRunning, error} = useAction()

  useEffect(() => {
    run(async () => {
      const found = await app.previewProject(link)
      if (!found.workspaceId) return setPreview(found)
      const workspace = await app.installProject(link)
      updateWorkspace(workspace)
      onOpen(workspace.id, link.adminCode && workspace.adminUrl)
    })
  }, [link, run, updateWorkspace, onOpen])

  const install = () =>
    run(async () => {
      const workspace = await app.installProject(link)
      updateWorkspace(workspace)
      if (!workspace.project?.command && !workspace.project?.setup) {
        onOpen(workspace.id, link.adminCode && workspace.adminUrl)
        return
      }
      setWorkspaceId(workspace.id)
    })

  const workspace = workspaces?.find(({id}) => id === workspaceId)
  const isDone = workspace?.project?.isConnected && !workspace.project.setup
  useEffect(() => {
    if (!isDone || !workspaceId) return
    const timer = setTimeout(() => onOpen(workspaceId), DONE_MILLISECONDS)
    return () => clearTimeout(timer)
  }, [isDone, workspaceId, onOpen])

  // Every step is the same dialog, so that going to the next one doesn't close it and open it.
  if (workspace?.project) {
    const {id, name, logo, project} = workspace
    return (
      <Dialog
        icon={<ProjectLogo name={name} logo={logo} size="card" />}
        title={name}
        description={copy.install.from(project.provider)}
        onClose={() => onOpen(id)}
        className="min-h-88"
      >
        <Connecting workspaceId={id} project={project} />
      </Dialog>
    )
  }
  if (!preview) {
    return (
      <Dialog title={copy.sidebar.add} onClose={onClose}>
        {error ? (
          <ErrorNotice error={error} />
        ) : (
          <p className="flex items-center gap-2.5 text-sm text-muted-foreground">
            <Spinner className="size-4" />
            {copy.install.loading}
          </p>
        )}
      </Dialog>
    )
  }
  const {name, logo, provider, host, command, package: source, mcpServers} = preview
  return (
    <Dialog
      icon={<ProjectLogo name={name} logo={logo} size="card" />}
      title={copy.install.title(name)}
      description={copy.install.from(provider)}
      onClose={onClose}
      className="min-h-88"
      footer={
        <>
          <Button onClick={onClose}>{copy.common.cancel}</Button>
          <Button variant="primary" disabled={isRunning} onClick={install}>
            {copy.install.accept}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <dl className="flex flex-col divide-y divide-border/70 border-y border-border/70 text-sm">
          <Fact name={copy.install.source} value={host} />
          {command ? (
            <Fact name={copy.install.program} value={command} detail={source ?? undefined} />
          ) : null}
          {mcpServers.length ? (
            <Fact
              name={copy.install.mcpServers}
              value={mcpServers.map(server => server.name).join(', ')}
              detail={mcpServers.map(server => server.host).join(', ')}
            />
          ) : null}
        </dl>
        <p className="flex gap-2.5 text-sm text-muted-foreground">
          <ShieldCheck className="mt-0.5 size-4 shrink-0" />
          {copy.install.trust}
        </p>
        {error ? <ErrorNotice error={error} /> : null}
      </div>
    </Dialog>
  )
}

function Fact({name, value, detail}: {name: string; value: string; detail?: string}) {
  return (
    <div className="flex items-baseline justify-between gap-6 py-2.5">
      <dt className="shrink-0 text-muted-foreground">{name}</dt>
      <dd className="selectable min-w-0 text-right font-medium wrap-anywhere">
        {value}
        {detail ? (
          <span className="block text-xs font-normal text-muted-foreground">{detail}</span>
        ) : null}
      </dd>
    </div>
  )
}

function Connecting({workspaceId, project}: {workspaceId: string; project: Project}) {
  const {setup, provider, isConnected} = project
  if (setup?.kind === 'failed') {
    return (
      <ErrorNotice
        error={setup.error}
        action={
          <Button onClick={() => app.connectProject(workspaceId)}>{copy.common.retry}</Button>
        }
      />
    )
  }
  if (!isConnected && !setup) {
    return <p className="text-sm">{copy.project.disconnected(provider)}</p>
  }
  return <ProjectSteps project={project} setup={setup} isRoomy />
}
