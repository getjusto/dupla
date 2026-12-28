import {Copy, ShieldQuestionMark} from 'lucide-react'
import {useState} from 'react'
import {Button} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useAction} from '../lib/useAction.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import type {Approval, ApprovalDecision} from '../types/index.ts'
import {Arguments} from './Arguments.tsx'

/**
 * What the automatic review left to the person: what is asked, the request itself, then the
 * answers. As in T3 Code.
 */
export function ApprovalCard({itemId, approval}: {itemId: string; approval: Approval}) {
  const {run, isRunning, error} = useAction()
  // The decision is taken once: the buttons stay off until the card goes away.
  const [isDecided, setIsDecided] = useState(false)
  const decide = (decision: ApprovalDecision) => {
    setIsDecided(true)
    run(() => app.decide(itemId, decision))
  }
  const isOff = isRunning || isDecided
  const {kind, detail, reason} = approval
  const {title} = copy.approval.kinds[kind]
  const isTool = kind === 'tool'
  const hasArguments = Object.keys(approval.arguments ?? {}).length > 0

  const request =
    kind === 'command'
      ? [detail]
      : [detail || title, reason, hasArguments && JSON.stringify(approval.arguments, null, 2)]
  return (
    <ContextMenu
      isPart
      items={
        <MenuItem
          icon={<Copy className="size-4" />}
          onSelect={() => copyText(request.filter(Boolean).join('\n'))}
        >
          {kind === 'command' ? copy.menu.copyCommand : copy.files.copy}
        </MenuItem>
      }
    >
      {/* biome-ignore lint/a11y/useSemanticElements: a fieldset can't have this layout */}
      <div
        role="group"
        aria-label={title}
        className="flex min-w-0 flex-col overflow-hidden rounded-xl bg-card text-sm shadow-card ring-1 ring-warning/40"
      >
        <div className="flex min-w-0 items-start gap-3 p-3.5 pb-3">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-warning/12 text-warning-foreground">
            <ShieldQuestionMark aria-hidden="true" className="size-4" />
          </span>
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <h2 className="font-medium wrap-anywhere">{isTool ? detail : title}</h2>
            <p className="selectable text-pretty text-muted-foreground wrap-anywhere">
              {reason ?? copy.approval.asks}
            </p>
          </div>
        </div>
        {isTool && !hasArguments ? null : (
          <div className="selectable mx-3.5 max-h-60 min-w-0 overflow-auto rounded-lg bg-canvas px-3 py-2.5">
            {isTool ? (
              <Arguments value={approval.arguments} />
            ) : (
              <code className="font-mono text-xs leading-5 whitespace-pre-wrap wrap-anywhere">
                {detail || title}
              </code>
            )}
          </div>
        )}
        {error ? (
          <div className="px-3.5 pt-3">
            <ErrorNotice error={error} />
          </div>
        ) : null}
        <div className="flex flex-wrap items-center justify-end gap-2 p-3.5">
          {approval.canAllowInSession ? (
            <Button
              variant="ghost"
              disabled={isOff}
              onClick={() => decide('approveInSession')}
              className="mr-auto -ml-2"
            >
              {copy.approval.approveInSession}
            </Button>
          ) : null}
          <Button disabled={isOff} onClick={() => decide('decline')}>
            {copy.approval.decline}
          </Button>
          <Button variant="primary" disabled={isOff} onClick={() => decide('approve')}>
            {copy.approval.approve}
          </Button>
        </div>
      </div>
    </ContextMenu>
  )
}
