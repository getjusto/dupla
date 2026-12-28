// What is under the pointer, for the menu of the right button. It runs in a world of its own,
// which the page can't see.
const readPlace = ({x, y}) => {
  const MAX_TEXT = 1000
  /** More than this and it is a part of the page, not something with a text. */
  const MAX_SHARED = 120
  const SECRET = 'input[type=password],input[autocomplete^=cc-],input[autocomplete=one-time-code]'
  const FIELD =
    'textarea,input:not([type=button],[type=checkbox],[type=color],[type=file],[type=image],[type=radio],[type=range],[type=reset],[type=submit])'
  const clean = text => (text ?? '').replace(/\s+/g, ' ').trim().slice(0, MAX_TEXT)
  const onTheWeb = address => (/^https?:/.test(address ?? '') ? address : null)

  let element = document.elementFromPoint(x, y)
  while (element?.shadowRoot) {
    const inner = element.shadowRoot.elementFromPoint(x, y)
    if (!inner || inner === element) break
    element = inner
  }
  const field = element?.closest(FIELD)
  const link = element?.closest('a[href]')
  const picture = element?.closest('img')

  /** Only whether there is something: what the person writes in a page stays in it. */
  const selectedIn = field => {
    try {
      return field.selectionEnd > field.selectionStart && !field.matches(SECRET) ? '…' : ''
    } catch {
      // Some types, such as email, don't tell it.
      return ''
    }
  }

  /**
   * The selected text that is under the pointer. WebKit selects by itself the word, or all of a
   * link: the first is offered as in any program of the Mac, and the second is already the link.
   */
  const selectedHere = () => {
    const selection = getSelection()
    if (!selection?.rangeCount) return ''
    const isHere = [...selection.getRangeAt(0).getClientRects()].some(
      ({left, right, top, bottom}) => x >= left && x <= right && y >= top && y <= bottom,
    )
    const text = clean(selection.toString())
    return isHere && text !== clean(link?.innerText) ? text : ''
  }

  const wordsAt = () => {
    for (let at = element; at && at !== document.body; at = at.parentElement) {
      const text = clean(at.getAttribute('aria-label') || at.innerText || at.alt || at.placeholder)
      if (!text) continue
      const isItsOwn = [...at.childNodes].some(node => node.nodeType === 3 && node.data.trim())
      return isItsOwn || text.length <= MAX_SHARED ? text : ''
    }
    return ''
  }

  const selected = field ? selectedIn(field) : selectedHere()
  return JSON.stringify({
    link: onTheWeb(link?.href),
    image: onTheWeb(picture?.currentSrc || picture?.src),
    selected,
    // What the person chose says better what they mean, but not a word that nobody chose.
    words: selected.includes(' ') ? selected : wordsAt(),
    isField: Boolean(field || element?.isContentEditable),
  })
}
