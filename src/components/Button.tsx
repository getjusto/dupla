import type {ComponentProps, ReactNode} from 'react'
import {Tooltip} from './Tooltip.tsx'

type Variant = 'primary' | 'secondary' | 'ghost'

const variants: Record<Variant, string> = {
  primary:
    'border-primary bg-primary text-primary-foreground shadow-xs inset-shadow-control hover:bg-primary/90 active:shadow-none',
  secondary:
    'border-input bg-popover text-foreground shadow-xs hover:bg-accent/50 active:shadow-none',
  ghost: 'border-transparent text-muted-foreground hover:bg-accent hover:text-foreground',
}

export function Button({
  variant = 'secondary',
  icon,
  children,
  className = '',
  ...props
}: ComponentProps<'button'> & {variant?: Variant; icon?: ReactNode}) {
  return (
    <button
      type="button"
      className={`inline-flex min-h-7 shrink-0 items-center justify-center gap-1.5 rounded-lg border py-0.5 text-sm font-medium transition-[box-shadow,scale] active:scale-[0.96] disabled:pointer-events-none disabled:opacity-60 ${icon ? 'pr-2.5 pl-2' : 'px-2.5'} ${variants[variant]} ${className}`}
      {...props}
    >
      {icon}
      {children}
    </button>
  )
}

/** A button with only an icon. `label` is its name for screen readers and its tooltip. */
export function IconButton({
  label,
  keys,
  children,
  className = '',
  ...props
}: ComponentProps<'button'> & {label: string; keys?: string}) {
  return (
    <Tooltip text={label} keys={keys}>
      <button
        type="button"
        aria-label={label}
        className={`inline-flex size-7 shrink-0 items-center justify-center rounded-lg text-muted-foreground transition-[scale] hover:bg-zinc-950/5 hover:text-foreground active:scale-[0.96] disabled:pointer-events-none disabled:opacity-50 aria-pressed:bg-zinc-950/6 aria-pressed:text-foreground ${className}`}
        {...props}
      >
        {children}
      </button>
    </Tooltip>
  )
}

/** Text that acts. */
export function LinkButton({className = '', ...props}: ComponentProps<'button'>) {
  return (
    <button
      type="button"
      className={`rounded-sm text-left text-sm text-muted-foreground underline decoration-zinc-950/20 underline-offset-2 hover:text-foreground disabled:text-zinc-400 ${className}`}
      {...props}
    />
  )
}
