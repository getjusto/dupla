import {partsOf} from '../lib/search.ts'

/** A text with what was searched for standing out. */
export function Found({
  text,
  search,
  className = 'bg-transparent font-semibold text-foreground',
}: {
  text: string
  search: string
  className?: string
}) {
  if (!search.trim()) return text
  return partsOf(text, search).map(({text, isFound}, index) =>
    isFound ? (
      // biome-ignore lint/suspicious/noArrayIndexKey: the parts of a text have no other name
      <mark key={index} className={className}>
        {text}
      </mark>
    ) : (
      text
    ),
  )
}
