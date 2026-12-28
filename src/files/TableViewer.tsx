import {Search, X} from 'lucide-react'
import {useDeferredValue, useMemo, useRef, useState} from 'react'
import {IconButton} from '../components/Button.tsx'
import {copy} from '../copy.ts'
import {useFind} from '../lib/finding.ts'
import {matches} from '../lib/search.ts'
import {DataTable} from '../panel/tables.tsx'

/** With fewer, all of it is on the screen. */
const MIN_TO_SEARCH = 12

/** A table of a file: all its rows, and a way to find the ones that matter. */
export function TableViewer({columns, rows}: {columns: string[]; rows: string[][]}) {
  const [search, setSearch] = useState('')
  const box = useRef<HTMLInputElement>(null)
  useFind('panel', () => box.current?.select())
  const wanted = useDeferredValue(search.trim())
  const found = useMemo(
    () => (wanted ? rows.filter(row => matches(row.join(' '), wanted)) : rows),
    [rows, wanted],
  )
  return (
    <>
      {rows.length < MIN_TO_SEARCH ? null : (
        <div className="flex h-10 shrink-0 items-center gap-2 border-b border-border/70 pr-2 pl-4">
          <Search aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
          <input
            ref={box}
            type="text"
            name="search-table"
            aria-label={copy.files.searchTable}
            placeholder={copy.files.searchTable}
            spellCheck={false}
            autoComplete="off"
            value={search}
            onChange={event => setSearch(event.target.value)}
            onKeyDown={event => {
              event.stopPropagation()
              if (event.key === 'Escape') setSearch('')
            }}
            className="min-w-0 flex-1 bg-transparent text-sm outline-none select-text placeholder:text-muted-foreground"
          />
          {wanted ? (
            <>
              <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                {copy.files.foundRows(found.length, rows.length)}
              </span>
              <IconButton label={copy.common.clear} onClick={() => setSearch('')}>
                <X className="size-4" />
              </IconButton>
            </>
          ) : null}
        </div>
      )}
      <div className="selectable min-h-0 flex-1 overflow-auto px-4 pb-6">
        {found.length ? (
          <DataTable columns={columns} rows={found} search={wanted} />
        ) : (
          <p className="pt-4 text-sm text-muted-foreground">{copy.files.noRows}</p>
        )}
      </div>
    </>
  )
}
