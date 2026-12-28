import {Maximize, Minus, Plus, SquareDashedMousePointer} from 'lucide-react'
import {type PointerEvent, useEffect, useLayoutEffect, useRef, useState} from 'react'
import {IconButton} from '../components/Button.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {Tooltip} from '../components/Tooltip.tsx'
import {copy} from '../copy.ts'
import {useObjectUrl} from '../lib/files.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {type Area, areaBetween, markPicture} from './markPicture.ts'

const MARGIN = 24
const MAX_ZOOM = 8
const STEP = 1.25
/** How much a pinch of the trackpad zooms. */
const PINCH = 0.01

interface Size {
  width: number
  height: number
}

/** A picture. It starts whole, and gets as near as the person wants, where they point. */
export function ImageViewer({
  content,
  type,
  onMeasure,
  onMark,
}: {
  content: ArrayBuffer
  type: string
  onMeasure: (measure: string) => void
  /** The person marked a part of it. Without this, they can't. */
  onMark?: ((marked: Blob) => void) | undefined
}) {
  const url = useObjectUrl(content, type)
  const scroller = useRef<HTMLDivElement>(null)
  const [area, setArea] = useState<Size>({width: 0, height: 0})
  const [picture, setPicture] = useState<Size | null>(null)
  /** `null` shows all of it. */
  const [zoom, setZoom] = useState<number | null>(null)
  const [isMarking, setIsMarking] = useState(false)
  /** The point of the picture that stays under the pointer, as a part of it, and where that is. */
  const anchor = useRef<{x: number; y: number; left: number; top: number} | null>(null)

  useLayoutEffect(() => {
    const element = scroller.current
    if (!element) return
    const measure = () => setArea({width: element.clientWidth, height: element.clientHeight})
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  const whole = picture
    ? Math.min(
        1,
        (area.width - MARGIN * 2) / picture.width,
        (area.height - MARGIN * 2) / picture.height,
      )
    : 1
  const scale = zoom ?? Math.max(whole, 0.01)

  const zoomTo = (next: number | null, point?: {x: number; y: number}) => {
    const element = scroller.current
    const box = element?.querySelector('img')?.getBoundingClientRect()
    if (element && box) {
      const frame = element.getBoundingClientRect()
      const x = point?.x ?? frame.left + frame.width / 2
      const y = point?.y ?? frame.top + frame.height / 2
      anchor.current = {
        x: (x - box.left) / box.width,
        y: (y - box.top) / box.height,
        left: x - frame.left,
        top: y - frame.top,
      }
    }
    // Smaller than whole is of no use.
    setZoom(next === null || next <= whole ? null : Math.min(next, MAX_ZOOM))
  }

  // biome-ignore lint/correctness/useExhaustiveDependencies: after each change of size
  useLayoutEffect(() => {
    const element = scroller.current
    const image = element?.querySelector('img')?.parentElement
    const point = anchor.current
    if (!element || !image || !point) return
    anchor.current = null
    element.scrollLeft = image.offsetLeft + point.x * image.offsetWidth - point.left
    element.scrollTop = image.offsetTop + point.y * image.offsetHeight - point.top
  }, [scale])

  // React listens to the wheel without letting it stop the page.
  const latest = useRef({scale, zoomTo})
  latest.current = {scale, zoomTo}
  useEffect(() => {
    const element = scroller.current
    const pinch = (event: WheelEvent) => {
      if (!event.ctrlKey && !event.metaKey) return
      event.preventDefault()
      const {scale, zoomTo} = latest.current
      zoomTo(scale * Math.exp(-event.deltaY * PINCH), {x: event.clientX, y: event.clientY})
    }
    element?.addEventListener('wheel', pinch, {passive: false})
    return () => element?.removeEventListener('wheel', pinch)
  }, [])

  /** Where the picture was taken from, while the person drags it. */
  const held = useRef<{x: number; y: number} | null>(null)
  const move = (event: PointerEvent<HTMLElement>) => {
    const element = scroller.current
    if (!element || !held.current) return
    element.scrollLeft -= event.clientX - held.current.x
    element.scrollTop -= event.clientY - held.current.y
    held.current = {x: event.clientX, y: event.clientY}
  }

  return (
    <ContextMenu
      isPart
      items={({x, y}) => (
        <>
          {onMark ? (
            <MenuItem
              icon={<SquareDashedMousePointer className="size-4" />}
              onSelect={() => setIsMarking(true)}
            >
              {copy.files.mark}
            </MenuItem>
          ) : null}
          <MenuItem
            icon={<Maximize className="size-4" />}
            onSelect={() => zoomTo(zoom === null ? 1 : null, {x, y})}
          >
            {zoom === null ? copy.files.realSize : copy.files.wholePicture}
          </MenuItem>
          <MenuItem
            icon={<Plus className="size-4" />}
            isDisabled={scale >= MAX_ZOOM}
            onSelect={() => zoomTo(scale * STEP, {x, y})}
          >
            {copy.files.zoomIn}
          </MenuItem>
          <MenuItem
            icon={<Minus className="size-4" />}
            isDisabled={zoom === null}
            onSelect={() => zoomTo(scale / STEP, {x, y})}
          >
            {copy.files.zoomOut}
          </MenuItem>
        </>
      )}
    >
      <div className="relative flex min-h-0 flex-1">
        <div ref={scroller} className="flex min-h-0 flex-1 overflow-auto bg-canvas">
          {url ? (
            <div
              style={
                picture
                  ? {width: picture.width * scale, height: picture.height * scale}
                  : {visibility: 'hidden', width: 1, height: 1}
              }
              className="relative m-auto shrink-0"
            >
              {/* biome-ignore lint/a11y/noStaticElementInteractions: the buttons and the scroll do the same */}
              <img
                src={url}
                alt=""
                draggable={false}
                onLoad={({currentTarget: {naturalWidth: width, naturalHeight: height}}) => {
                  setPicture({width, height})
                  onMeasure(`${width} × ${height}`)
                }}
                onDoubleClick={({clientX: x, clientY: y}) =>
                  zoomTo(zoom === null ? 1 : null, {x, y})
                }
                onPointerDown={event => {
                  if (zoom === null || event.button !== 0) return
                  event.currentTarget.setPointerCapture(event.pointerId)
                  held.current = {x: event.clientX, y: event.clientY}
                }}
                onPointerMove={move}
                onLostPointerCapture={() => {
                  held.current = null
                }}
                className={`checkerboard size-full shadow-card ${zoom === null ? 'rounded-md' : 'cursor-grab active:cursor-grabbing'}`}
              />
              {isMarking && onMark ? (
                <MarkingLayer
                  onMark={async area => {
                    setIsMarking(false)
                    const image = scroller.current?.querySelector('img')
                    const marked = image && (await markPicture(image, area))
                    if (marked) onMark(marked)
                  }}
                  onCancel={() => setIsMarking(false)}
                />
              ) : null}
            </div>
          ) : null}
        </div>
        {isMarking ? (
          <p className="animate-rise pointer-events-none absolute inset-x-0 top-3 mx-auto w-fit rounded-full bg-zinc-900 px-3 py-1.5 text-sm text-white shadow-popup">
            {copy.files.markHelp}
          </p>
        ) : null}
        <div className="absolute right-3 bottom-3 flex items-center rounded-lg bg-card/95 p-0.5 shadow-card ring-1 ring-zinc-950/10">
          {onMark ? (
            <>
              <IconButton
                label={copy.files.mark}
                aria-pressed={isMarking}
                onClick={() => setIsMarking(!isMarking)}
              >
                <SquareDashedMousePointer className="size-4" />
              </IconButton>
              <span className="mx-0.5 h-4 w-px bg-zinc-950/10" />
            </>
          ) : null}
          <IconButton
            label={copy.files.zoomOut}
            disabled={zoom === null}
            onClick={() => zoomTo(scale / STEP)}
          >
            <Minus className="size-4" />
          </IconButton>
          <Tooltip text={zoom === null ? copy.files.realSize : copy.files.wholePicture}>
            <button
              type="button"
              onClick={() => zoomTo(zoom === null ? 1 : null)}
              className="h-7 min-w-12 rounded-md text-xs text-muted-foreground tabular-nums hover:text-foreground"
            >
              {Math.round(scale * 100)} %
            </button>
          </Tooltip>
          <IconButton
            label={copy.files.zoomIn}
            disabled={scale >= MAX_ZOOM}
            onClick={() => zoomTo(scale * STEP)}
          >
            <Plus className="size-4" />
          </IconButton>
        </div>
      </div>
    </ContextMenu>
  )
}

/** Under this it was a click and not a part of the picture. */
const MIN_AREA = 0.01

/** Over a picture: the person draws around what they want to change. */
function MarkingLayer({onMark, onCancel}: {onMark: (area: Area) => void; onCancel: () => void}) {
  const [corner, setCorner] = useState<{x: number; y: number} | null>(null)
  const [area, setArea] = useState<Area | null>(null)
  const pointIn = (event: PointerEvent<HTMLElement>) => {
    const box = event.currentTarget.getBoundingClientRect()
    return {x: (event.clientX - box.left) / box.width, y: (event.clientY - box.top) / box.height}
  }
  useEffect(() => {
    // Before the file, which Esc closes.
    const leave = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.stopPropagation()
      onCancel()
    }
    window.addEventListener('keydown', leave, true)
    return () => window.removeEventListener('keydown', leave, true)
  }, [onCancel])
  return (
    <div
      onPointerDown={event => {
        if (event.button !== 0) return
        event.currentTarget.setPointerCapture(event.pointerId)
        setCorner(pointIn(event))
      }}
      onPointerMove={event => corner && setArea(areaBetween(corner, pointIn(event)))}
      onPointerUp={() => {
        setCorner(null)
        if (area && area.width > MIN_AREA && area.height > MIN_AREA) onMark(area)
        else setArea(null)
      }}
      className="absolute inset-0 cursor-crosshair touch-none overflow-hidden rounded-md"
    >
      {area ? (
        <div
          style={{
            left: `${area.left * 100}%`,
            top: `${area.top * 100}%`,
            width: `${area.width * 100}%`,
            height: `${area.height * 100}%`,
          }}
          className="absolute rounded-xs shadow-[0_0_0_9999px] ring-2 shadow-zinc-950/35 ring-red-500"
        />
      ) : null}
    </div>
  )
}
