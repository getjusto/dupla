import type {ReactNode} from 'react'
import {Button, LinkButton} from '../components/Button.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useAppVersion} from '../lib/appVersion.ts'
import type {AppUpdate} from '../types/index.ts'

/** Which version this is, and how the next one is going. */
export function AppVersion() {
  const version = useAppVersion()
  if (!version) return null
  return (
    <div className="flex flex-col items-start gap-1 px-2.5 pb-1 text-xs text-pretty text-muted-foreground">
      <p className="font-medium text-foreground/80 tabular-nums">
        {copy.appName} {version.version}
      </p>
      {version.update ? (
        <>
          <p role="status">{statusText(version.update)}</p>
          {actionOf(version.update)}
        </>
      ) : null}
    </div>
  )
}

function statusText(update: AppUpdate): string {
  const {updates} = copy
  switch (update.kind) {
    case 'downloading':
      return updates.downloading(update.version)
    case 'ready':
      return updates.ready(update.version)
    default:
      return updates[update.kind]
  }
}

function actionOf(update: AppUpdate): ReactNode {
  switch (update.kind) {
    case 'ready':
      return (
        <Button className="mt-1.5 text-xs whitespace-nowrap" onClick={app.restartToUpdate}>
          {copy.updates.restart}
        </Button>
      )
    case 'current':
    case 'failed':
      return (
        <LinkButton className="text-xs" onClick={app.checkAppUpdate}>
          {update.kind === 'failed' ? copy.common.retry : copy.updates.check}
        </LinkButton>
      )
    default:
      return null
  }
}
