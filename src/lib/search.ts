/** Without capitals or accents, so «menu» finds «Menú». One letter for each one of the text. */
export function plain(text: string): string {
  return [...text].map(letter => letter.normalize('NFD').charAt(0).toLowerCase()).join('')
}

export function wordsOf(search: string): string[] {
  return plain(search).split(/\s+/).filter(Boolean)
}

/** Whether `text` has every word of `search`, in any order. */
export function matches(text: string, search: string): boolean {
  const known = plain(text)
  return wordsOf(search).every(word => known.includes(word))
}

export interface Part {
  text: string
  isFound: boolean
}

/** `text` cut where the words of `search` start and end. */
export function partsOf(text: string, search: string): Part[] {
  const letters = [...text]
  const known = plain(text)
  const isFound = letters.map(() => false)
  for (const word of wordsOf(search)) {
    for (let at = known.indexOf(word); at >= 0; at = known.indexOf(word, at + word.length)) {
      isFound.fill(true, at, at + word.length)
    }
  }
  const parts: Part[] = []
  for (const [index, letter] of letters.entries()) {
    const last = parts.at(-1)
    if (last && last.isFound === isFound[index]) last.text += letter
    else parts.push({text: letter, isFound: isFound[index] ?? false})
  }
  return parts
}
