import {useState} from 'react'
import {LinkButton} from '../components/Button.tsx'
import {copy} from '../copy.ts'

/** `productId` → `Product id`. */
function fieldName(key: string): string {
  const words = key.replace(/([a-z0-9])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' ')
  return words.charAt(0).toUpperCase() + words.slice(1).toLowerCase()
}

const LONG_TEXT = 600

/** A page or a long description starts folded, and says how much is left to read. */
function LongText({text}: {text: string}) {
  const [isOpen, setIsOpen] = useState(text.length <= LONG_TEXT)
  return (
    <div className="flex flex-col items-start gap-1">
      <p className="text-sm whitespace-pre-wrap wrap-anywhere">
        {isOpen ? text : `${text.slice(0, LONG_TEXT)}…`}
      </p>
      {isOpen ? null : (
        <LinkButton onClick={() => setIsOpen(true)}>
          {copy.values.showAll((text.length - LONG_TEXT).toLocaleString('es'))}
        </LinkButton>
      )}
    </div>
  )
}

/** What an empty value says: in a change, it can remove what was there. */
function emptyText(value: unknown): string | null {
  if (value === null) return copy.values.emptyValue
  if (value === '') return copy.values.emptyText
  if (Array.isArray(value) && !value.length) return copy.values.emptyList
  if (typeof value === 'object' && !Object.keys(value as object).length) {
    return copy.values.emptyObject
  }
  return null
}

/** What a tool receives, complete, as a list people can read. */
export function Arguments({value}: {value: unknown}) {
  const empty = emptyText(value)
  if (empty) return <p className="text-sm text-muted-foreground">{empty}</p>
  if (typeof value === 'boolean') {
    return <p className="text-sm">{value ? copy.values.yes : copy.values.no}</p>
  }
  if (typeof value !== 'object') return <LongText text={String(value)} />
  const entries = Array.isArray(value)
    ? value.map((entry, index) => [`${index + 1}`, entry] as const)
    : Object.entries(value as object)
  return (
    <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1.5 text-sm">
      {entries.map(([key, entry]) => {
        const isNested = typeof entry === 'object' && emptyText(entry) === null
        return (
          <div key={key} className={isNested ? 'col-span-2 flex flex-col gap-1' : 'contents'}>
            <dt className="max-w-48 text-muted-foreground">{fieldName(key)}</dt>
            <dd className={isNested ? 'border-l border-border pl-3' : 'min-w-0'}>
              <Arguments value={entry} />
            </dd>
          </div>
        )
      })}
    </dl>
  )
}
