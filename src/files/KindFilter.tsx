import {copy} from '../copy.ts'
import {type Format, formatOf} from './formats.ts'

/** The groups people think in, and not every type of file. */
export const KIND_GROUPS = {
  pictures: ['image'],
  documents: ['pdf', 'document', 'markdown', 'text'],
  tables: ['table', 'sheets'],
  pages: ['html'],
  videos: ['video', 'audio'],
} satisfies Record<string, Format[]>

export type KindGroup = keyof typeof KIND_GROUPS

const GROUPS = Object.keys(KIND_GROUPS) as KindGroup[]

export function isOfKind(path: string, group: KindGroup | null): boolean {
  const formats: Format[] = group ? KIND_GROUPS[group] : []
  return group === null || formats.includes(formatOf(path))
}

/** Shows only the files of one kind. Only the kinds there are. */
export function KindFilter({
  paths,
  value,
  onChange,
}: {
  paths: string[]
  /** `null` shows all. */
  value: KindGroup | null
  onChange: (group: KindGroup | null) => void
}) {
  const groups = GROUPS.filter(group => paths.some(path => isOfKind(path, group)))
  if (groups.length < 2) return null
  return (
    <div
      role="radiogroup"
      aria-label={copy.files.filter}
      className="flex shrink-0 gap-1 overflow-x-auto px-3 pt-2 [scrollbar-width:none]"
    >
      {[null, ...groups].map(group => (
        <label
          key={group ?? 'all'}
          className="relative flex h-7 shrink-0 items-center rounded-full border border-border px-3 text-xs text-muted-foreground hover:text-foreground has-checked:border-foreground has-checked:bg-foreground has-checked:text-white has-focus-visible:outline-2 has-focus-visible:outline-offset-1 has-focus-visible:outline-primary"
        >
          <input
            type="radio"
            name="kind"
            checked={group === value}
            onChange={() => onChange(group)}
            className="absolute inset-0 appearance-none outline-none"
          />
          {group ? copy.files.groups[group] : copy.files.allKinds}
        </label>
      ))}
    </div>
  )
}
