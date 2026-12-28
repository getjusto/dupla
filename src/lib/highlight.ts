/** Marks words that are on the screen without changing what is drawn: it can still be edited,
 * selected and copied. Its color is in `styles.css`. */
import {plain, wordsOf} from './search.ts'

const NAME = 'found'

/** Where each letter of `text` starts. The searches count letters, and the pages halves of them. */
function offsetsOf(text: string): number[] {
  let offset = 0
  const offsets = [...text].map(letter => {
    const start = offset
    offset += letter.length
    return start
  })
  return [...offsets, offset]
}

/** Marks `search` in `root`: as it is written, or else each one of its words. */
export function highlight(root: Element, search: string): Range | null {
  const ranges: Range[] = []
  const phrase = plain(search.trim())
  const isPhrase = plain(root.textContent ?? '').includes(phrase)
  const wanted = isPhrase ? [phrase] : wordsOf(search)
  const texts = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  while (texts.nextNode()) {
    const node = texts.currentNode
    const text = node.nodeValue ?? ''
    const known = plain(text)
    const offsets = offsetsOf(text)
    for (const word of wanted.filter(Boolean)) {
      for (let at = known.indexOf(word); at >= 0; at = known.indexOf(word, at + word.length)) {
        const range = document.createRange()
        range.setStart(node, offsets[at] ?? 0)
        range.setEnd(node, offsets[at + word.length] ?? text.length)
        ranges.push(range)
      }
    }
  }
  ranges.sort((a, b) => a.compareBoundaryPoints(Range.START_TO_START, b))
  // macOS 13 may not have it: the person still arrives at the place.
  if ('highlights' in CSS) CSS.highlights.set(NAME, new Highlight(...ranges))
  return ranges[0] ?? null
}

export function clearHighlight() {
  if ('highlights' in CSS) CSS.highlights.delete(NAME)
}
