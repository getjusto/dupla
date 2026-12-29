import {X} from 'lucide-react'
import {AlertDialog, Dialog as RadixDialog} from 'radix-ui'
import type {ReactNode} from 'react'
import {copy} from '../copy.ts'
import {useCoverBrowser} from '../panel/coverBrowser.ts'
import {Button, IconButton} from './Button.tsx'
import {ignoreWindowBar} from './WindowBar.tsx'

export const OVERLAY = 'animate-fade fixed inset-0 z-40 bg-zinc-950/20'
export const CONTENT =
  'animate-enter fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100dvh---spacing(12))] w-[calc(100%---spacing(8))] -translate-1/2 flex-col rounded-2xl bg-white shadow-2xl ring-1 ring-zinc-950/10 focus:outline-none'

export function Dialog({
  icon,
  title,
  description,
  onClose,
  children,
  footer,
  width = 'max-w-md',
  className = '',
}: {
  icon?: ReactNode
  title: string
  description?: string
  onClose: () => void
  children: ReactNode
  footer?: ReactNode
  width?: string
  className?: string
}) {
  useCoverBrowser()
  return (
    <RadixDialog.Root open onOpenChange={open => !open && onClose()}>
      <RadixDialog.Portal>
        <RadixDialog.Overlay className={OVERLAY} />
        <RadixDialog.Content
          onOpenAutoFocus={focusItself}
          onInteractOutside={ignoreWindowBar}
          className={`${CONTENT} ${width} ${className}`}
          {...(description ? {} : {'aria-describedby': undefined})}
        >
          <div className={`flex items-start gap-4 px-6 ${icon ? 'pt-6 pb-5' : 'pt-5 pb-4'}`}>
            {icon}
            <div
              className={`flex min-w-0 flex-1 flex-col ${icon ? 'gap-0.5 self-center' : 'gap-1'}`}
            >
              <RadixDialog.Title className="text-base font-semibold text-balance text-foreground">
                {title}
              </RadixDialog.Title>
              {description ? (
                <RadixDialog.Description className="text-sm text-pretty text-muted-foreground">
                  {description}
                </RadixDialog.Description>
              ) : null}
            </div>
            <RadixDialog.Close asChild>
              <IconButton label={copy.common.close} className="-mr-2">
                <X className="size-4" />
              </IconButton>
            </RadixDialog.Close>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-6">{children}</div>
          {footer ? (
            <div className="flex justify-end gap-2 border-t border-zinc-950/8 px-6 py-4">
              {footer}
            </div>
          ) : null}
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  )
}

/** Opens without a chosen control: the first one closes it, and Enter would do that. */
function focusItself(event: Event) {
  event.preventDefault()
  if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus()
}

/** Asks before something that can't be undone. */
export function ConfirmDialog({
  title,
  body,
  action,
  onConfirm,
  onClose,
}: {
  title: string
  body: string
  action: string
  onConfirm: () => void
  onClose: () => void
}) {
  useCoverBrowser()
  return (
    <AlertDialog.Root open onOpenChange={open => !open && onClose()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className={OVERLAY} />
        <AlertDialog.Content className={`${CONTENT} max-w-sm gap-1.5 p-6`}>
          <AlertDialog.Title className="text-base font-semibold text-balance text-foreground">
            {title}
          </AlertDialog.Title>
          <AlertDialog.Description className="text-sm text-pretty text-muted-foreground">
            {body}
          </AlertDialog.Description>
          <div className="flex justify-end gap-2 pt-4">
            <AlertDialog.Cancel asChild>
              <Button>{copy.common.cancel}</Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action asChild>
              <Button variant="primary" onClick={onConfirm}>
                {action}
              </Button>
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  )
}
