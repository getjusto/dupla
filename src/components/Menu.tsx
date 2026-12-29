import {Check, ChevronRight} from 'lucide-react'
import {DropdownMenu} from 'radix-ui'
import type {ReactNode} from 'react'
import {keysText} from '../lib/system.ts'

export const MENU =
  'animate-enter z-50 min-w-48 max-w-80 overflow-y-auto rounded-lg border border-zinc-950/10 bg-popover p-1 shadow-popup'

const ITEM = 'flex min-h-7 items-center gap-2.5 rounded-md px-2 py-1 text-sm outline-none'

/** What a button opens. The menus of the right button are in `menus/ContextMenu.tsx`. */
export function Menu({
  trigger,
  children,
  align = 'start',
  side = 'bottom',
  onCloseAutoFocus,
}: {
  trigger: ReactNode
  children: ReactNode
  /** Without it, the focus goes back to the button. */
  onCloseAutoFocus?: (event: Event) => void
  align?: 'start' | 'end'
  side?: 'top' | 'bottom'
}) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>{trigger}</DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align={align}
          side={side}
          sideOffset={4}
          collisionPadding={8}
          {...(onCloseAutoFocus && {onCloseAutoFocus})}
          className={`max-h-80 origin-(--radix-dropdown-menu-content-transform-origin) ${MENU}`}
        >
          {children}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  )
}

export function MenuItem({
  icon,
  children,
  detail,
  isDetailImportant = false,
  keys,
  checked,
  isDestructive = false,
  isDisabled = false,
  onSelect,
}: {
  icon?: ReactNode
  children: ReactNode
  detail?: string | undefined
  isDetailImportant?: boolean
  /** The keys that do the same. */
  keys?: string | undefined
  checked?: boolean
  isDestructive?: boolean
  isDisabled?: boolean
  onSelect: () => void
}) {
  const color = isDisabled
    ? 'text-zinc-400'
    : isDestructive
      ? 'text-error-foreground data-highlighted:bg-error/8'
      : 'text-foreground data-highlighted:bg-zinc-950/6'
  return (
    <DropdownMenu.Item
      disabled={isDisabled}
      onSelect={onSelect}
      // It is only what the right button opened: another one of it does nothing here.
      onContextMenu={event => event.preventDefault()}
      className={`${ITEM} ${color}`}
    >
      {icon ? (
        <span className={isDestructive || isDisabled ? '' : 'text-muted-foreground'}>{icon}</span>
      ) : null}
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="truncate">{children}</div>
        {detail ? (
          <div
            className={`truncate text-xs ${isDetailImportant ? 'text-warning-foreground' : 'text-muted-foreground'}`}
          >
            {detail}
          </div>
        ) : null}
      </div>
      {checked ? <Check className="size-4 shrink-0 text-muted-foreground" /> : null}
      {keys ? (
        <kbd className="shrink-0 pl-3 font-sans text-xs text-muted-foreground">
          {keysText(keys)}
        </kbd>
      ) : null}
    </DropdownMenu.Item>
  )
}

/** Choices that open beside their name. */
export function Submenu({
  icon,
  title,
  children,
}: {
  icon?: ReactNode
  title: string
  children: ReactNode
}) {
  return (
    <DropdownMenu.Sub>
      <DropdownMenu.SubTrigger
        className={`${ITEM} data-highlighted:bg-zinc-950/6 data-[state=open]:bg-zinc-950/6`}
      >
        {icon ? <span className="text-muted-foreground">{icon}</span> : null}
        <span className="min-w-0 flex-1 truncate">{title}</span>
        <ChevronRight className="size-3.5 shrink-0 text-muted-foreground" />
      </DropdownMenu.SubTrigger>
      <DropdownMenu.Portal>
        <DropdownMenu.SubContent
          sideOffset={2}
          alignOffset={-5}
          collisionPadding={8}
          className={`max-h-(--radix-dropdown-menu-content-available-height) origin-top-left ${MENU}`}
        >
          {children}
        </DropdownMenu.SubContent>
      </DropdownMenu.Portal>
    </DropdownMenu.Sub>
  )
}

export function MenuLabel({children}: {children: ReactNode}) {
  return (
    <DropdownMenu.Label className="px-2 pt-1.5 pb-1 text-xs text-muted-foreground">
      {children}
    </DropdownMenu.Label>
  )
}

export function MenuSeparator() {
  return <DropdownMenu.Separator className="mx-2 my-1 h-px bg-zinc-950/8" />
}
