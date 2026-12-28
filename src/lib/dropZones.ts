/**
 * Where files can be let go. Each place says what it does with them, and the whole window follows
 * the one under the pointer: two places never answer to the same files.
 */
import {useEffect, useEffectEvent, useSyncExternalStore} from 'react'
import {type Attachable, readTransfer} from './attachments.ts'
import {carriedFiles} from './fileDrag.ts'

export interface Drop {
  /** Paths of the ones that already are in the workspace. There are of one kind or the other. */
  known: readonly string[]
  /** The ones that come from outside. */
  attachables: Attachable[]
}

interface Zone {
  onDrop: (drop: Drop) => void
  /** Where the pointer is, in the window. */
  onOver?: (x: number, y: number) => void
  /** Whether it has something to do with these files of the workspace. */
  accepts?: (known: readonly string[]) => boolean
}

export interface HeldFiles {
  /** Paths of the ones of the workspace. Of the others WebKit doesn't tell how many there are. */
  known: readonly string[]
  /** The place under the pointer, if it takes them. */
  over: string | null
}

/** Attribute of the elements of a place, with its id. */
const ATTRIBUTE = 'data-drop-zone'
/** What is let go apart from every place goes to the message. */
export const MESSAGE_ZONE = 'message'
/** The pointer sends an event all the time it is over the window. */
const LEFT_MS = 400

const zones = new Map<string, Zone>()
const listeners = new Set<() => void>()
let held: HeldFiles | null = null
let timer: ReturnType<typeof setTimeout> | undefined

function hold(next: HeldFiles | null) {
  if (held?.over === next?.over && held?.known === next?.known) return
  held = next
  for (const listener of listeners) listener()
}

/** The innermost place that takes them. */
function zoneAt(target: EventTarget | null, known: readonly string[]): string | null {
  let element = target instanceof Element ? target.closest(`[${ATTRIBUTE}]`) : null
  if (!element) return zones.has(MESSAGE_ZONE) ? MESSAGE_ZONE : null
  while (element) {
    const id = element.getAttribute(ATTRIBUTE) ?? ''
    const zone = zones.get(id)
    if (zone && (!known.length || (zone.accepts?.(known) ?? true))) return id
    element = element.parentElement?.closest(`[${ATTRIBUTE}]`) ?? null
  }
  return null
}

function handle(event: DragEvent) {
  const data = event.dataTransfer
  // What is open over the window isn't one of the places.
  if (!data?.types.includes('Files') || document.querySelector('[role=dialog]')) return
  event.preventDefault()
  event.stopPropagation()
  const known = carriedFiles()
  const over = zoneAt(event.target, known)
  const zone = over === null ? undefined : zones.get(over)
  data.dropEffect = zone ? 'copy' : 'none'
  clearTimeout(timer)
  if (event.type === 'drop') {
    hold(null)
    zone?.onDrop({known, attachables: known.length ? [] : readTransfer(data)})
    return
  }
  hold({over, known})
  zone?.onOver?.(event.clientX, event.clientY)
  // WebKit doesn't say whether it left the window or went to another element.
  timer = setTimeout(() => hold(null), LEFT_MS)
}

const EVENTS = ['dragenter', 'dragover', 'drop'] as const

function register(id: string, zone: Zone): () => void {
  if (!zones.size) for (const name of EVENTS) window.addEventListener(name, handle, true)
  zones.set(id, zone)
  return () => {
    if (zones.get(id) === zone) zones.delete(id)
    if (!zones.size) for (const name of EVENTS) window.removeEventListener(name, handle, true)
  }
}

/** What the person holds over the window now. `null` when nothing. */
export function useHeldFiles(): HeldFiles | null {
  return useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => held,
  )
}

/** Makes a place of the elements that get what it answers. */
export function useDropZone(id: string, {onDrop, onOver, accepts}: Zone) {
  const drop = useEffectEvent(onDrop)
  const over = useEffectEvent((x: number, y: number) => onOver?.(x, y))
  const isWanted = useEffectEvent((known: readonly string[]) => accepts?.(known) ?? true)
  useEffect(
    () =>
      register(id, {
        onDrop: files => drop(files),
        onOver: (x, y) => over(x, y),
        accepts: known => isWanted(known),
      }),
    [id],
  )
  return {[ATTRIBUTE]: id}
}
