import {ArrowDown, ArrowUp} from 'lucide-react'
import {useMemo, useState} from 'react'
import {Found} from '../components/Found.tsx'
import {useGrowing} from '../components/useGrowing.ts'
import {copy} from '../copy.ts'
import {readColumn} from '../lib/numbers.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {TableItems} from '../menus/TableItems.tsx'
import type {ComparisonRow, Table} from '../types/index.ts'

const HEAD =
  'sticky top-0 bg-card py-2 pr-4 text-left font-medium whitespace-nowrap text-muted-foreground inset-shadow-[0_-1px] inset-shadow-border last:pr-0'
const CELL = 'border-b border-zinc-950/6 py-2 pr-4 align-top wrap-anywhere last:pr-0'

/** A text up to here is never cut in two lines. */
const SHORT_TEXT = 20

/**
 * Without a width, the longest column leaves the others with so little that their words break in
 * the middle. A table that doesn't fit then moves sideways.
 */
function widthOf(text: string): string {
  return text.length > SHORT_TEXT ? 'min-w-40' : 'whitespace-nowrap'
}

const words = new Intl.Collator('es', {numeric: true, sensitivity: 'base'})

interface Order {
  column: number
  isDescending: boolean
}

/** The rows that are drawn at once. */
const STEP = 200

export function DataTable({
  columns,
  rows,
  search = '',
  limit,
}: Table & {
  /** Stands out in the cells. */
  search?: string
  /** Draws only the first ones, in the order they are seen. */
  limit?: number | undefined
}) {
  const [order, setOrder] = useState<Order | null>(null)
  /** Of the columns that only have them, by row. They line up on the right. */
  const numbers = useMemo(
    () => columns.map((_, column) => readColumn(rows.map(row => row[column] ?? ''))),
    [columns, rows],
  )
  const sorted = useMemo(() => {
    if (!order) return rows
    const {column, isDescending} = order
    const direction = isDescending ? -1 : 1
    const values = numbers[column]
    const places = rows.map((_, index) => index)
    places.sort((a, b) => {
      if (!values)
        return words.compare(rows[a]?.[column] ?? '', rows[b]?.[column] ?? '') * direction
      const [first, second] = [values[a] ?? null, values[b] ?? null]
      // The empty ones go at the end, whatever the order is.
      if (first === null || second === null) return Number(first === null) - Number(second === null)
      return (first - second) * direction
    })
    return places.flatMap(place => (rows[place] ? [rows[place]] : []))
  }, [rows, order, numbers])
  const {shown, more} = useGrowing(rows, sorted.length, STEP)
  const isGrowing = limit === undefined && shown < sorted.length
  const align = (column: number) => (numbers[column] ? 'text-right' : '')

  /** Numbers start with the largest, and the third time the table is as it came. */
  const sortBy = (column: number) =>
    setOrder(known => {
      const startsDescending = Boolean(numbers[column])
      if (known?.column !== column) return {column, isDescending: startsDescending}
      return known.isDescending === startsDescending
        ? {column, isDescending: !startsDescending}
        : null
    })

  return (
    <ContextMenu
      isPart
      items={({target}) => (
        <TableItems
          target={target}
          columns={columns}
          rows={sorted}
          onSort={setOrder}
          isSorted={order !== null}
        />
      )}
    >
      <table className="w-full text-sm tabular-nums">
        <thead>
          <tr>
            {columns.map((column, index) => {
              const isSorted = order?.column === index
              const Arrow = order?.isDescending ? ArrowDown : ArrowUp
              return (
                <th
                  // biome-ignore lint/suspicious/noArrayIndexKey: two columns can have the same name
                  key={index}
                  scope="col"
                  aria-sort={
                    isSorted ? (order.isDescending ? 'descending' : 'ascending') : undefined
                  }
                  className={`${HEAD} ${align(index)}`}
                >
                  <button
                    type="button"
                    title={copy.panel.sort}
                    onClick={() => sortBy(index)}
                    className={`inline-flex items-center gap-1 rounded-sm hover:text-foreground ${isSorted ? 'text-foreground' : ''}`}
                  >
                    {column}
                    {isSorted ? <Arrow className="size-3" /> : null}
                  </button>
                </th>
              )
            })}
          </tr>
        </thead>
        <tbody>
          {sorted.slice(0, limit ?? shown).map((row, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: two rows can be the same
            <tr key={index} className="hover:bg-canvas/60">
              {row.map((cell, column) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the columns never move
                <td key={column} className={`${CELL} ${widthOf(cell)} ${align(column)}`}>
                  <Found text={cell} search={search} className="rounded-xs bg-amber-200" />
                </td>
              ))}
            </tr>
          ))}
          {isGrowing ? (
            <tr ref={more}>
              <td colSpan={columns.length} className="h-10" />
            </tr>
          ) : null}
        </tbody>
      </table>
    </ContextMenu>
  )
}

export function ComparisonTable({
  rows,
  limit,
}: {
  rows: ComparisonRow[]
  /** Draws only the first ones. */
  limit?: number | undefined
}) {
  return (
    <ContextMenu
      isPart
      items={({target}) => (
        <TableItems
          target={target}
          columns={[copy.panel.name, copy.panel.before, copy.panel.after]}
          rows={rows.map(({name, before, after}) => [name, before, after])}
        />
      )}
    >
      <table className="w-full text-sm tabular-nums">
        <thead>
          <tr>
            <th scope="col" className={HEAD}>
              <span className="sr-only">{copy.panel.name}</span>
            </th>
            <th scope="col" className={HEAD}>
              {copy.panel.before}
            </th>
            <th scope="col" className={HEAD}>
              {copy.panel.after}
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.slice(0, limit).map(({name, before, after}, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: two rows can have the same name
            <tr key={index}>
              <th scope="row" className={`${CELL} ${widthOf(name)} text-left font-medium`}>
                {name}
              </th>
              <td className={`${CELL} ${widthOf(before)} text-muted-foreground`}>{before}</td>
              <td
                className={`${CELL} ${widthOf(after)} ${before === after ? 'text-muted-foreground' : 'font-medium'}`}
              >
                {after}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </ContextMenu>
  )
}
