import {type KeyboardEvent, useEffect, useEffectEvent, useRef} from 'react'
import {parentOf} from '../lib/references.ts'
import {isWindows} from '../lib/system.ts'
import {openMenuAt} from '../menus/place.ts'
import {useFileActions} from './fileActions.ts'
import type {Selection} from './useSelection.ts'

/** Attribute of the button that opens each file, with its path. */
export const FILE_ATTRIBUTE = 'data-file'
/** Letters written one after the other look for the same name. */
const SAME_WORD_MS = 700

const words = new Intl.Collator('es', {sensitivity: 'base'})

/** The one that is `step` places away, or in the next line of the grid. */
function neighbour(items: HTMLElement[], current: HTMLElement, key: string) {
  const index = items.indexOf(current)
  const top = (item: HTMLElement | undefined) => item?.getBoundingClientRect().top ?? 0
  const columns = Math.max(1, items.filter(item => top(item) === top(items[0])).length)
  const step = {ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns}[key]
  if (!step) return undefined
  const next = items[index + step]
  // The last line can be shorter: it goes to its end.
  const isLastLine = top(current) === top(items.at(-1))
  return next ?? (key === 'ArrowDown' && !isLastLine ? items.at(-1) : undefined)
}

/** The file that has the keyboard, if one does. */
function focusedFile(): string | null {
  return document.activeElement?.getAttribute(FILE_ATTRIBUTE) ?? null
}

/**
 * ⌘A and ⌘C are of the Edit menu of the Mac, so they never come as keys. WebKit does what they
 * say where the cursor was last, which can be the message: a file with the keyboard goes first.
 * The pointer can't start these with a file focused, because pressing it takes the focus away.
 */
function useEditMenu({
  onSelectAll,
  onCopy,
}: {
  onSelectAll: () => void
  onCopy: (path: string) => void
}) {
  const selectAll = useEffectEvent((event: Event) => {
    if (focusedFile() === null) return
    event.preventDefault()
    onSelectAll()
  })
  const allowCopy = useEffectEvent((event: Event) => {
    if (focusedFile() !== null) event.preventDefault()
  })
  const copy = useEffectEvent((event: Event) => {
    const path = focusedFile()
    if (path === null) return
    event.preventDefault()
    onCopy(path)
  })
  useEffect(() => {
    const listeners = {
      selectstart: (event: Event) => selectAll(event),
      // Without text to copy, the menu does nothing unless this says that there is something.
      beforecopy: (event: Event) => allowCopy(event),
      copy: (event: Event) => copy(event),
    }
    for (const [name, listener] of Object.entries(listeners)) {
      document.addEventListener(name, listener)
    }
    return () => {
      for (const [name, listener] of Object.entries(listeners)) {
        document.removeEventListener(name, listener)
      }
    }
  }, [])
}

/** The keys of Finder, or of the Explorer, while the person is in the list of files. */
export function useFileKeys({
  folder,
  selection,
  onRename,
  onGoTo,
}: {
  folder: string
  selection: Selection
  onRename: (path: string) => void
  onGoTo: (folder: string) => void
}) {
  const {copy, remove} = useFileActions()
  const written = useRef({text: '', at: 0})
  useEditMenu({
    onSelectAll: selection.selectAll,
    onCopy: path => copy(selection.paths.length ? selection.paths : [path]),
  })

  return (event: KeyboardEvent<HTMLElement>) => {
    const target = event.target as HTMLElement
    const path = target.getAttribute(FILE_ATTRIBUTE)
    if (event.key === 'Escape' && selection.paths.length) {
      event.preventDefault()
      selection.clear()
      return
    }
    if (path === null) return
    const items = [...event.currentTarget.querySelectorAll<HTMLElement>(`[${FILE_ATTRIBUTE}]`)]
    const chosen = selection.paths.length ? selection.paths : [path]
    const run = (action: () => void) => {
      event.preventDefault()
      event.stopPropagation()
      action()
    }
    if (isWindows && event.key === 'Delete') run(() => remove(chosen))
    if (isWindows && event.key === 'Backspace') run(() => onGoTo(parentOf(folder)))
    if (event.metaKey) {
      if (event.key === 'Backspace') run(() => remove(chosen))
      if (event.key === 'ArrowUp') run(() => onGoTo(parentOf(folder)))
      if (event.key === 'ArrowDown') run(() => target.click())
      return
    }
    if (event.key === 'F2') run(() => onRename(path))
    // The menu of the file, where everything else is.
    if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
      const {left, bottom} = target.getBoundingClientRect()
      run(() => openMenuAt({x: left + 24, y: bottom - 24}))
    }
    const next = neighbour(items, target, event.key)
    if (next) {
      run(() => {
        next.focus()
        if (event.shiftKey) {
          if (!selection.has(path)) selection.toggle(path, false)
          selection.toggle(next.getAttribute(FILE_ATTRIBUTE) ?? '', true)
        }
      })
      return
    }
    // Writing goes to the first one that is called like that.
    if ([...event.key].length !== 1 || event.key === ' ' || event.ctrlKey || event.altKey) return
    const {text, at} = written.current
    const now = event.timeStamp
    const search = now - at < SAME_WORD_MS ? text + event.key : event.key
    written.current = {text: search, at: now}
    const nameOf = (item: HTMLElement) => {
      const known = item.getAttribute(FILE_ATTRIBUTE) ?? ''
      return known.replace(/\/$/, '').split('/').at(-1) ?? ''
    }
    const found = items.find(
      item => words.compare(nameOf(item).slice(0, search.length), search) === 0,
    )
    if (found) run(() => found.focus())
  }
}
