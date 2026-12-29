import {Tooltip as RadixTooltip} from 'radix-ui'
import type {FocusEvent, ReactNode} from 'react'
import {keysText} from '../lib/system.ts'

/** The first one waits a little; going from one control to the next doesn't. */
export function TooltipProvider({children}: {children: ReactNode}) {
  return (
    <RadixTooltip.Provider delayDuration={450} skipDelayDuration={300} disableHoverableContent>
      {children}
    </RadixTooltip.Provider>
  )
}

/**
 * The name of a control and the keys that do the same. It opens up, away from the page of the
 * browser: that one would cover it.
 */
export function Tooltip({
  text,
  keys,
  children,
}: {
  text: string
  keys?: string | undefined
  /** The control. */
  children: ReactNode
}) {
  return (
    <RadixTooltip.Root>
      <RadixTooltip.Trigger asChild onFocus={ignoreUnseenFocus}>
        {children}
      </RadixTooltip.Trigger>
      <RadixTooltip.Portal>
        <RadixTooltip.Content
          side="top"
          sideOffset={5}
          collisionPadding={6}
          className="pointer-events-none z-50 flex max-w-64 items-center gap-2 rounded-md bg-zinc-900 px-2 py-1 text-xs text-white shadow-popup"
        >
          {text}
          {keys ? <span className="shrink-0 text-white/60">{keysText(keys)}</span> : null}
        </RadixTooltip.Content>
      </RadixTooltip.Portal>
    </RadixTooltip.Root>
  )
}

/**
 * Only the keyboard's focus opens it. A control also gets the focus alone, for example when a
 * dialog closes, with the pointer somewhere else.
 */
function ignoreUnseenFocus(event: FocusEvent<HTMLElement>) {
  if (!event.currentTarget.matches(':focus-visible')) event.preventDefault()
}
