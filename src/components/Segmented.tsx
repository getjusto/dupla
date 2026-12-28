import type {ReactNode} from 'react'
import {Tooltip} from './Tooltip.tsx'

/** A few ways of seeing the same thing, one at a time. */
export function Segmented<Value extends string>({
  label,
  options,
  value,
  onChange,
  className = '',
}: {
  label: string
  options: {value: Value; label: string; icon: ReactNode}[]
  value: Value
  /** `control` is what was used, to find what is around it. */
  onChange: (value: Value, control: Element) => void
  className?: string
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={`flex shrink-0 rounded-lg bg-canvas p-0.5 ${className}`}
    >
      {options.map(option => (
        <Tooltip key={option.value} text={option.label}>
          <label className="relative flex h-6 w-7 items-center justify-center rounded-md text-muted-foreground hover:text-foreground has-checked:bg-card has-checked:text-foreground has-checked:shadow-card has-focus-visible:outline-2 has-focus-visible:outline-primary">
            <input
              type="radio"
              aria-label={option.label}
              checked={option.value === value}
              onChange={event => onChange(option.value, event.currentTarget)}
              className="absolute inset-0 appearance-none outline-none"
            />
            {option.icon}
          </label>
        </Tooltip>
      ))}
    </div>
  )
}
