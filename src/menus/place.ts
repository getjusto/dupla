/** What is under the pointer when the person uses the right button. */
import {app} from '../lib/app.ts'

/** Text that the person can write. The one of the terminal is only there for its keys. */
const FIELD =
  'input:not([type=radio],[type=checkbox],[type=range],[type=file]),textarea:not(.xterm-helper-textarea),[contenteditable=true]'
/** Its spelling is looked at before the menu opens, but nobody waits longer for it. */
const SPELLING_MS = 150
const WORD = /^[\p{L}\p{M}'’-]+$/u

/** A text field as it was, to go on with it once the menu closes. */
export interface FieldPlace {
  field: HTMLElement
  hasSelection: boolean
  /** Of the word under the pointer, if it is wrong. */
  corrections: string[]
  /** Gives it back the keyboard and what was selected in it. */
  resume: () => void
}

/** Where a menu opens, in the window. */
export interface Point {
  x: number
  y: number
}

/** A text that isn't in a field. */
export interface SelectedText {
  text: string
  /** WebKit forgets it each time the keyboard moves, as it does through a menu. */
  selectAgain: () => void
}

export interface MenuPlace extends Point {
  target: Element
  /** What the person had selected there. */
  selected: SelectedText | null
  /** The text field they are in, which has its own actions. */
  field: FieldPlace | null
}

function selectedText(): string {
  return window.getSelection()?.toString().trim() ?? ''
}

/** Before the right button went down. */
let selectedBefore = ''

/** Has to listen before any menu opens. Answers how to stop. */
export function watchSelection(): () => void {
  const read = () => {
    selectedBefore = selectedText()
  }
  document.addEventListener('pointerdown', read, true)
  return () => document.removeEventListener('pointerdown', read, true)
}

/** The text the person selected, if `target` is a part of it. */
function selectedAt(target: Element): SelectedText | null {
  const selection = window.getSelection()
  const text = selectedText()
  if (!text || !selection?.rangeCount) return null
  // WebKit selects the word under the right button. The menu is about what is there, not that word.
  if (text !== selectedBefore) {
    selection.removeAllRanges()
    return null
  }
  const range = selection.getRangeAt(0).cloneRange()
  if (!range.intersectsNode(target)) return null
  const selectAgain = () => {
    if (selection.rangeCount) return
    selection.addRange(range)
  }
  return {text, selectAgain}
}

/** The field that `target` is in, seen from `frame`: something inside a text isn't its text. */
function fieldAt(target: Element, frame: Element): HTMLElement | null {
  const field = target.closest<HTMLElement>(FIELD)
  if (!field || (field !== frame && field.contains(frame))) return null
  return field
}

function isTextInput(field: HTMLElement): field is HTMLInputElement | HTMLTextAreaElement {
  return field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement
}

/** The text of a field and the part that is selected in it. */
function readField(field: HTMLElement): {text: string; start: number; end: number} {
  if (isTextInput(field)) {
    const {value: text, selectionStart, selectionEnd} = field
    return {text, start: selectionStart ?? 0, end: selectionEnd ?? 0}
  }
  const selection = window.getSelection()
  const node = selection?.anchorNode
  if (!selection || node !== selection.focusNode || !(node instanceof Text)) {
    return {text: selectedText(), start: 0, end: selectedText().length}
  }
  const {anchorOffset, focusOffset} = selection
  const [start, end] = [Math.min(anchorOffset, focusOffset), Math.max(anchorOffset, focusOffset)]
  return {text: node.data, start, end}
}

function keep(field: HTMLElement): () => void {
  if (isTextInput(field)) {
    const {selectionStart, selectionEnd} = field
    return () => {
      field.focus({preventScroll: true})
      field.setSelectionRange(selectionStart, selectionEnd)
    }
  }
  const selection = window.getSelection()
  const range = selection?.rangeCount ? selection.getRangeAt(0).cloneRange() : null
  return () => {
    field.focus({preventScroll: true})
    if (!range || !selection || !field.contains(range.commonAncestorContainer)) return
    selection.removeAllRanges()
    selection.addRange(range)
  }
}

/** What a menu needs to know of a click on `target`, for the menu of `frame`. */
export function readPlace(target: Element, frame: Element, point: Point): MenuPlace {
  const field = fieldAt(target, frame)
  if (!field) return {...point, target, selected: selectedAt(target), field: null}
  const {start, end} = readField(field)
  const known = {field, hasSelection: end > start, corrections: [], resume: keep(field)}
  return {...point, target, selected: null, field: known}
}

/** The same field, with how its word is written if it is wrong. */
export async function withCorrections(place: FieldPlace): Promise<FieldPlace> {
  const {text, start, end} = readField(place.field)
  if (!place.field.spellcheck || !WORD.test(text.slice(start, end))) return place
  const late = new Promise<string[]>(resolve => setTimeout(() => resolve([]), SPELLING_MS))
  const known = app.corrections(text, start, end - start).catch(() => [])
  return {...place, corrections: await Promise.race([known, late])}
}

/** The keyboard only leaves the field while its menu is open: the person goes on there. */
export function isForMenu({relatedTarget}: {relatedTarget: EventTarget | null}): boolean {
  return relatedTarget instanceof Element && relatedTarget.closest('[role=menu]') !== null
}

/** Opens the menu of what is in this point of the window, as if the person asked for it there. */
export function openMenuAt({x, y}: Point) {
  const target = document.elementFromPoint(x, y)
  target?.dispatchEvent(
    new MouseEvent('contextmenu', {bubbles: true, cancelable: true, clientX: x, clientY: y}),
  )
}
