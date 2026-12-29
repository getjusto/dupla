import {keysText} from '../lib/system.ts'

/** A key that does the same as the control beside it. */
export function Kbd({children}: {children: string}) {
  return (
    <kbd className="pointer-events-none inline-flex h-5 min-w-5 items-center justify-center rounded bg-zinc-950/7 px-1 font-sans text-xs font-medium text-muted-foreground">
      {keysText(children)}
    </kbd>
  )
}
