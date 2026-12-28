import {ChevronDown, ChevronUp, X} from 'lucide-react'
import {type Ref, useEffect, useImperativeHandle, useRef} from 'react'
import {copy} from '../copy.ts'
import {IconButton} from './Button.tsx'

export interface FindBarHandle {
  select: () => void
}

/** Looks for something in what is on the screen, as every browser does. */
export function FindBar({
  ref,
  label,
  search,
  result,
  hasFound,
  onSearch,
  onBefore,
  onAfter,
  onEnter = 'before',
  onClose,
  className = '',
}: {
  ref?: Ref<FindBarHandle>
  label: string
  search: string
  /** How it goes, in words. */
  result: string
  hasFound: boolean
  onSearch: (search: string) => void
  onBefore: () => void
  onAfter: () => void
  /** Where Enter goes: a page is read down, and a chat is searched up. With ⇧, the other way. */
  onEnter?: 'before' | 'after'
  onClose: () => void
  className?: string
}) {
  const box = useRef<HTMLInputElement>(null)
  useImperativeHandle(ref, () => ({select: () => box.current?.select()}))
  useEffect(() => box.current?.focus(), [])
  return (
    <search className={`flex h-10 items-center gap-1 pr-1.5 pl-3 ${className}`}>
      <input
        ref={box}
        type="text"
        name="find"
        aria-label={label}
        placeholder={label}
        spellCheck={false}
        autoComplete="off"
        value={search}
        onChange={event => onSearch(event.target.value)}
        onKeyDown={event => {
          if (event.nativeEvent.isComposing) return
          event.stopPropagation()
          if (event.key === 'Escape') onClose()
          if (event.key !== 'Enter') return
          if ((onEnter === 'before') === event.shiftKey) onAfter()
          else onBefore()
        }}
        className="h-7 min-w-0 flex-1 bg-transparent text-sm outline-none select-text placeholder:text-muted-foreground"
      />
      <span role="status" className="shrink-0 px-1 text-xs text-muted-foreground tabular-nums">
        {search.trim() ? result : ''}
      </span>
      <IconButton
        label={copy.find.before}
        keys={onEnter === 'before' ? '↩' : '⇧↩'}
        disabled={!hasFound}
        onClick={onBefore}
      >
        <ChevronUp className="size-4" />
      </IconButton>
      <IconButton
        label={copy.find.after}
        keys={onEnter === 'before' ? '⇧↩' : '↩'}
        disabled={!hasFound}
        onClick={onAfter}
      >
        <ChevronDown className="size-4" />
      </IconButton>
      <IconButton label={copy.common.close} keys="Esc" onClick={onClose}>
        <X className="size-4" />
      </IconButton>
    </search>
  )
}
