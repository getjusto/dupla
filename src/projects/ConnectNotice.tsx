import {Unplug} from 'lucide-react'
import {Button} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import type {Workspace} from '../types/index.ts'
import {ProjectSteps} from './ProjectSteps.tsx'

/** Over the message box, while the assistant can't use the project. */
export function ConnectNotice({workspace: {id, project}}: {workspace: Workspace}) {
  if (!project || (project.isConnected && !project.setup)) return null
  const {setup, provider} = project
  const connect = () => app.connectProject(id)
  if (setup?.kind === 'failed') {
    return (
      <ErrorNotice
        error={setup.error}
        action={<Button onClick={connect}>{copy.common.retry}</Button>}
      />
    )
  }
  if (setup) {
    return (
      <div className="rounded-xl bg-card px-4 py-3.5 shadow-card ring-1 ring-zinc-950/8">
        <ProjectSteps project={project} setup={setup} />
      </div>
    )
  }
  return (
    <div className="flex items-center gap-3 rounded-xl bg-card py-3 pr-3 pl-3.5 text-sm shadow-card ring-1 ring-warning/40">
      <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-warning/12 text-warning-foreground">
        <Unplug className="size-4" />
      </span>
      <p className="min-w-0 flex-1">{copy.project.disconnectedBody(provider)}</p>
      <Button variant="primary" onClick={connect}>
        {copy.project.connect}
      </Button>
    </div>
  )
}
