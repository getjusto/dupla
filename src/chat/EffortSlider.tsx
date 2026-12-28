import {type CSSProperties, useEffect, useEffectEvent, useId, useRef, useState} from 'react'
import {copy} from '../copy.ts'

export function effortName(effort: string): string {
  const names: Record<string, string> = copy.models.efforts
  return names[effort] ?? effort
}

/**
 * How much the model reasons, one stop per level. It keeps its own position, so another model
 * needs another `key`.
 */
export function EffortSlider({
  levels,
  initial,
  onChoose,
}: {
  levels: string[]
  /** Nothing when the assistant decides and doesn't say its level. */
  initial: string | null
  onChoose: (level: string) => void
}) {
  const id = useId()
  const input = useRef<HTMLInputElement>(null)
  const [level, setLevel] = useState(initial)
  const last = levels.length - 1
  const position = level === null ? null : Math.max(0, levels.indexOf(level))
  const name = level === null ? copy.models.default : effortName(level)

  const read = () => levels[input.current?.valueAsNumber ?? 0] ?? null
  const commit = () => {
    const chosen = read()
    setLevel(chosen)
    if (chosen) onChoose(chosen)
  }
  const onLetGo = useEffectEvent(commit)
  // The browser's own `change` comes once, when the person lets go. React's comes at every stop.
  useEffect(() => {
    const slider = input.current
    slider?.addEventListener('change', onLetGo)
    return () => slider?.removeEventListener('change', onLetGo)
  }, [])

  return (
    <div className="flex flex-col gap-2 rounded-lg bg-canvas px-3 py-2.5">
      <div className="flex items-baseline justify-between text-sm">
        <label htmlFor={id} className="text-muted-foreground">
          {copy.models.effort}
        </label>
        <output htmlFor={id} className="font-medium">
          {name}
        </output>
      </div>
      <div
        style={{'--progress': (position ?? 0) / last} as CSSProperties}
        className="relative flex h-5 items-center [--thumb:--spacing(5)]"
      >
        <div className="absolute inset-x-0 h-1.5 overflow-hidden rounded-full bg-zinc-950/10">
          {position === null ? null : (
            <div className="h-full w-[calc(var(--thumb)/2+(100%-var(--thumb))*var(--progress))] bg-primary" />
          )}
        </div>
        <div className="absolute inset-x-[calc(var(--thumb)/2)] flex justify-between">
          {levels.map((name, stop) => (
            <div key={name} className="flex w-0 justify-center">
              <div
                className={`shrink-0 rounded-full ${position === null ? 'size-2.5 bg-white ring-1 ring-zinc-950/20' : stop < position ? 'size-1 bg-white/60' : 'size-1 bg-zinc-950/25'}`}
              />
            </div>
          ))}
        </div>
        <input
          ref={input}
          id={id}
          name="effort"
          type="range"
          min={0}
          max={last}
          step={1}
          defaultValue={position ?? Math.floor(last / 2)}
          aria-valuetext={name}
          onInput={() => setLevel(read())}
          // Without a level the handle is hidden, and a click where it waits changes nothing.
          onClick={() => level === null && commit()}
          data-unset={level === null || undefined}
          className="slider relative w-full data-unset:[&::-webkit-slider-thumb]:opacity-0"
        />
      </div>
      <div className="flex justify-between text-xs text-muted-foreground">
        <p>{copy.models.effortLow}</p>
        <p>{copy.models.effortHigh}</p>
      </div>
    </div>
  )
}
