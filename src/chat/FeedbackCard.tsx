import {CircleCheck, Copy, MessageSquareShare} from 'lucide-react'
import {useContext} from 'react'
import {Button} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {sizeText} from '../files/formats.ts'
import {app} from '../lib/app.ts'
import {fileName} from '../lib/files.ts'
import {useAction} from '../lib/useAction.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import type {Feedback, FeedbackFile} from '../types/index.ts'
import {ChatContext} from './chatContext.ts'

/**
 * What the assistant proposes to tell the makers of the app. It shows everything that would be
 * sent, because nothing is until the person accepts.
 */
export function FeedbackCard({itemId, feedback}: {itemId: string; feedback: Feedback}) {
  const {run, isRunning, error} = useAction()
  const {category, text, task, files, appVersion, system, assistant, model, project} = feedback
  const isSent = feedback.status === 'sent'
  const details = [
    `${copy.appName} ${appVersion}`,
    system,
    model ?? copy.models.agents[assistant],
    project,
  ]
  return (
    <ContextMenu
      isPart
      items={
        <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(text)}>
          {copy.menu.copyFeedback}
        </MenuItem>
      }
    >
      {/* biome-ignore lint/a11y/useSemanticElements: a fieldset can't have this layout */}
      <div
        role="group"
        aria-label={copy.feedback.title}
        className="flex min-w-0 flex-col overflow-hidden rounded-xl bg-card text-sm shadow-card ring-1 ring-zinc-950/10"
      >
        <div className="flex min-w-0 items-start gap-3 p-3.5 pb-3">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-canvas text-muted-foreground">
            <MessageSquareShare aria-hidden="true" className="size-4" />
          </span>
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <h2 className="font-medium">{copy.feedback.title}</h2>
            <p className="text-pretty text-muted-foreground">
              {isSent ? copy.feedback.sent : copy.feedback.hint}
            </p>
          </div>
          {isSent ? (
            <CircleCheck
              aria-hidden="true"
              className="mt-1.5 size-4 shrink-0 text-muted-foreground"
            />
          ) : null}
        </div>
        <div className="selectable mx-3.5 flex max-h-80 min-w-0 flex-col gap-2.5 overflow-auto rounded-lg bg-canvas px-3 py-2.5">
          <p className="whitespace-pre-wrap wrap-anywhere">
            <span className="font-medium">{copy.feedback.categories[category]}.</span> {text}
          </p>
          {task ? (
            <p className="whitespace-pre-wrap text-muted-foreground wrap-anywhere">
              {copy.feedback.task}: {task}
            </p>
          ) : null}
        </div>
        {files.length ? (
          <ul role="list" className="flex flex-col px-2 pt-2">
            {files.map(file => (
              <li key={file.path}>
                <FileRow file={file} />
              </li>
            ))}
          </ul>
        ) : null}
        {isSent ? null : (
          <p className="selectable px-3.5 pt-2.5 text-xs text-muted-foreground wrap-anywhere">
            {copy.feedback.alsoSent}: {details.filter(Boolean).join(', ')}
          </p>
        )}
        {error ? (
          <div className="px-3.5 pt-3">
            <ErrorNotice error={error} />
          </div>
        ) : null}
        {isSent ? (
          <div className="h-3.5" />
        ) : (
          <div className="flex flex-wrap items-center justify-end gap-2 p-3.5">
            <Button disabled={isRunning} onClick={() => run(() => app.declineFeedback(itemId))}>
              {copy.feedback.decline}
            </Button>
            <Button
              variant="primary"
              disabled={isRunning}
              icon={isRunning ? <Spinner className="size-3.5" /> : null}
              onClick={() => run(() => app.sendFeedback(itemId))}
            >
              {isRunning ? copy.feedback.sending : copy.feedback.send}
            </Button>
          </div>
        )}
      </div>
    </ContextMenu>
  )
}

/** The person can look at it before sending it. */
function FileRow({file: {path, size}}: {file: FeedbackFile}) {
  const {openFile} = useContext(ChatContext)
  return (
    <button
      type="button"
      title={path}
      onClick={() => openFile(path)}
      className="flex w-full items-center gap-2.5 rounded-lg p-1.5 text-left hover:bg-canvas"
    >
      <FileThumbnail path={path} size="small" />
      <span className="min-w-0 truncate">{fileName(path)}</span>
      <span className="ml-auto shrink-0 pr-1 text-xs text-muted-foreground tabular-nums">
        {sizeText(size)}
      </span>
    </button>
  )
}
