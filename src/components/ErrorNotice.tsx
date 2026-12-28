import {ChevronRight, CircleAlert, Copy} from 'lucide-react'
import type {ReactNode} from 'react'
import {copy} from '../copy.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import type {StoredError} from '../types/index.ts'
import {MenuItem} from './Menu.tsx'

function message(code: string): string {
  return code in copy.errors ? copy.errors[code as keyof typeof copy.errors] : copy.errors.internal
}

/** What went wrong, in words, with the technical detail one click away. */
export function ErrorNotice({
  error,
  note,
  action,
}: {
  error: StoredError
  /** What else the person should know. */
  note?: string | undefined
  action?: ReactNode
}) {
  const report = [message(error.code), note, error.detail].filter(Boolean).join('\n')
  return (
    <ContextMenu
      items={
        <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(report)}>
          {copy.menu.copyError}
        </MenuItem>
      }
    >
      <div
        role="alert"
        className="flex gap-3 rounded-xl bg-card p-3.5 text-sm shadow-card ring-1 ring-error/30"
      >
        <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-error/8 text-error-foreground">
          <CircleAlert className="size-4" />
        </span>
        <div className="flex min-w-0 flex-1 flex-col gap-1.5 pt-1.5">
          <p className="text-pretty">
            {message(error.code)}
            {note ? ` ${note}` : null}
          </p>
          {error.detail ? (
            <details className="group text-muted-foreground">
              <summary className="flex w-fit list-none items-center gap-1 rounded-sm text-xs hover:text-foreground">
                {copy.common.showDetail}
                <ChevronRight className="size-3 group-open:rotate-90" />
              </summary>
              <p className="selectable mt-1.5 max-h-40 overflow-auto rounded-lg bg-canvas px-2.5 py-2 font-mono text-xs wrap-anywhere">
                {error.detail}
              </p>
            </details>
          ) : null}
          {action ? <div className="flex flex-wrap gap-2 pt-1.5">{action}</div> : null}
        </div>
      </div>
    </ContextMenu>
  )
}
