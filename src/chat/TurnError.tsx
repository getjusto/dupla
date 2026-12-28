import {Button} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {comingText} from '../lib/dates.ts'
import type {ChatAgent} from '../lib/models.ts'
import type {StoredError} from '../types/index.ts'

/** Errors the person solves with their assistant's account. */
const ACCOUNT_ERRORS = ['agentNotInstalled', 'agentOutdated', 'agentNotSignedIn']

/** What can be done about an answer that didn't end. */
export interface WaysOut {
  /** Where the person sees the limits of their account. */
  usageUrl: string | undefined
  /** Another assistant that can go on with it. */
  other: ChatAgent | undefined
  onResume: (message: string) => void
  onSwitch: (agent: ChatAgent, message: string) => void
  onSetUpAgent: () => void
}

/** Why a message couldn't be answered, with the way out. */
export function TurnError({
  error,
  message,
  ways,
}: {
  error: StoredError
  /** What the person asked, while it can still be answered. */
  message: string | null
  ways: WaysOut
}) {
  const {usageUrl, other, onResume, onSwitch, onSetUpAgent} = ways
  const isOfAccount = ACCOUNT_ERRORS.includes(error.code)
  const isOfUsage = error.code === 'usageLimitReached'
  const renewsAt =
    isOfUsage && error.renewsAt && error.renewsAt > Date.now() ? error.renewsAt : null
  const actions = [
    isOfAccount ? (
      <Button key="setup" onClick={onSetUpAgent}>
        {copy.chat.setUpAgent}
      </Button>
    ) : null,
    isOfUsage && other && message !== null ? (
      <Button key="other" variant="primary" onClick={() => onSwitch(other, message)}>
        {copy.chat.continueWith(copy.models.agents[other])}
      </Button>
    ) : null,
    message === null ? null : (
      <Button key="retry" onClick={() => onResume(message)}>
        {copy.common.retry}
      </Button>
    ),
    isOfUsage && usageUrl ? (
      <Button key="usage" onClick={() => app.openWeb(usageUrl)}>
        {copy.chat.manageUsage}
      </Button>
    ) : null,
  ].filter(Boolean)
  return (
    <ErrorNotice
      error={error}
      note={renewsAt ? copy.chat.renews(comingText(renewsAt)) : undefined}
      action={actions.length ? actions : null}
    />
  )
}
