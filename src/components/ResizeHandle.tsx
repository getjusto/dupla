import {MoveHorizontal} from 'lucide-react'
import {useState} from 'react'
import {copy} from '../copy.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {useCoverBrowser} from '../panel/coverBrowser.ts'
import {MenuItem} from './Menu.tsx'

const STEP = 24

/** The space between two parts of the window, which changes the width of one of them. */
export function ResizeHandle({
  label,
  width,
  min,
  max,
  side,
  onResize,
  onKeep,
  onReset,
}: {
  label: string
  width: number
  min: number
  max: number
  /** Where the part that changes is. */
  side: 'left' | 'right'
  onResize: (width: number) => void
  /** The person let it go here. */
  onKeep: (width: number) => void
  onReset: () => void
}) {
  const [from, setFrom] = useState<{x: number; width: number} | null>(null)
  const direction = side === 'left' ? 1 : -1
  return (
    <>
      <ContextMenu
        items={
          <MenuItem icon={<MoveHorizontal className="size-4" />} onSelect={onReset}>
            {copy.menu.usualWidth}
          </MenuItem>
        }
      >
        {/* biome-ignore lint/a11y/useSemanticElements: a separator that can be moved */}
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label={label}
          title={label}
          aria-valuenow={width}
          aria-valuemin={min}
          aria-valuemax={max}
          tabIndex={0}
          // Dragging it doesn't select the text beside it.
          onMouseDown={event => event.preventDefault()}
          onPointerDown={event => {
            if (event.button !== 0) return
            event.currentTarget.setPointerCapture(event.pointerId)
            setFrom({x: event.clientX, width})
          }}
          onPointerMove={event =>
            from && onResize(from.width + (event.clientX - from.x) * direction)
          }
          onPointerUp={() => {
            if (!from) return
            setFrom(null)
            onKeep(width)
          }}
          onDoubleClick={onReset}
          onKeyDown={event => {
            const step = {ArrowLeft: -STEP, ArrowRight: STEP}[event.key]
            if (!step) return
            onResize(width + step * direction)
            onKeep(width + step * direction)
          }}
          className="group flex w-2 shrink-0 cursor-col-resize items-center justify-center rounded-full"
        >
          <span
            className={`h-10 w-0.75 rounded-full bg-zinc-950/20 transition-opacity delay-75 ${from ? '' : 'opacity-0 group-hover:opacity-100'}`}
          />
        </div>
      </ContextMenu>
      {/* The page takes the pointer when it is over it. */}
      {from ? <Cover /> : null}
    </>
  )
}

function Cover() {
  useCoverBrowser()
  return null
}
