import type {ReactNode} from 'react'

/**
 * Around a place where files can be let go, while the person holds some. What is under it is still
 * seen.
 */
export function DropArea({
  isOver,
  children,
}: {
  /** The pointer is on it. Otherwise it only says that it is there. */
  isOver: boolean
  /** What letting them go there does. */
  children?: ReactNode
}) {
  return (
    <div
      aria-hidden="true"
      className={`animate-fade pointer-events-none absolute inset-1.5 z-10 flex items-end justify-center rounded-lg border-2 border-dashed pb-4 transition-colors ${isOver ? 'border-primary bg-primary/6' : 'border-primary/25'}`}
    >
      {isOver ? children : null}
    </div>
  )
}

export function DropLabel({icon, children}: {icon: ReactNode; children: string}) {
  return (
    <span className="animate-enter flex min-w-0 items-center gap-2 rounded-full bg-primary py-2 pr-4 pl-3 text-sm font-medium text-primary-foreground shadow-popup">
      {icon}
      <span className="truncate">{children}</span>
    </span>
  )
}
