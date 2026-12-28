/**
 * Reads the numbers that people write in tables. The same `12.500` is twelve thousand in Chile and
 * twelve and a half in Mexico: the rest of its column tells which one it is.
 */
import type {Cell} from '../types/index.ts'

/** What is written where there is no number. */
const NOTHING = /^(?:[-–—]+|n\/?a|s\/?[id])?$/i
/** `$`, `US$`, `S/`, `CLP`, `€`, before or after the number. */
const COIN = String.raw`(?:[A-Z]{1,3}\$|\$|€|£|S\/\.?|Bs\.?|CLP|ARS|MXN|PEN|COP|USD|EUR|UYU|BRL)`
const NUMBER = new RegExp(
  String.raw`^([-+−]?)\s*(${COIN})?\s*([-+−]?)\s*(\d[\d.,]*)\s*(%|${COIN})?$`,
  'i',
)

interface Written {
  isNegative: boolean
  digits: string
  /** What is around it. */
  before: string
  after: string
}

/** Excel keeps up to 15 digits of a number: the rest of a longer code would be lost. */
const MAX_DIGITS = 15
const PHONE_DIGITS = 8
const MAX_DECIMALS = 4

/** Digits that name something, as a code, a date or a phone. As a number they would change. */
function isName(digits: string, sign: string): boolean {
  if (/^0\d/.test(digits)) return true
  const count = digits.replaceAll(/\D/g, '').length
  if (count > MAX_DIGITS || (sign === '+' && count >= PHONE_DIGITS && !/\D/.test(digits)))
    return true
  // `12.05.2026`: between thousands there are always three.
  const marks = digits.match(/[.,]/g) ?? []
  const repeated = ['.', ','].find(mark => marks.filter(other => other === mark).length > 1)
  if (!repeated) return false
  const [whole = ''] = digits.split(repeated === '.' ? ',' : '.')
  return !/^\d{1,3}([.,]\d{3})+$/.test(whole)
}

/** `undefined` when it isn't a number, and `null` when there is nothing. */
function split(text: string): Written | null | undefined {
  // The spaces that don't break a line, which some programs put between the digits.
  const trimmed = text.replaceAll(/[\u00a0\u202f]/g, ' ').trim()
  if (NOTHING.test(trimmed)) return null
  const match = NUMBER.exec(trimmed)
  if (!match) return undefined
  const [, sign = '', before = '', innerSign = '', digits = '', after = ''] = match
  if (isName(digits, sign + innerSign)) return undefined
  return {isNegative: /[-−]/.test(sign + innerSign), digits, before, after}
}

/** The mark of the decimals in a column: `null` when none of its numbers has any. */
function decimalMark(numbers: readonly string[]): '.' | ',' | null {
  for (const digits of numbers) {
    const [point, comma] = [digits.lastIndexOf('.'), digits.lastIndexOf(',')]
    // With both, the last one is of the decimals.
    if (point >= 0 && comma >= 0) return point > comma ? '.' : ','
  }
  for (const digits of numbers) {
    const [mark] = /[.,]/.exec(digits) ?? []
    if (!mark) continue
    const parts = digits.split(mark)
    // Two of them, or three digits after it, is how thousands are written. Not after a zero.
    if (parts.length === 2 && (parts[1]?.length !== 3 || parts[0] === '0')) return mark as '.' | ','
  }
  return null
}

function numericValue({digits, isNegative}: Written, mark: '.' | ',' | null): number {
  const other = mark === '.' ? /,/g : /\./g
  const plain = mark
    ? digits.replaceAll(other, '').replace(mark, '.')
    : digits.replaceAll(/[.,]/g, '')
  return isNegative ? -Number(plain) : Number(plain)
}

/**
 * The numbers of a column, with `null` where there is nothing. The whole answer is `null` when the
 * column has something else.
 */
export function readColumn(cells: readonly string[]): (number | null)[] | null {
  const written = cells.map(split)
  if (written.includes(undefined) || written.every(cell => !cell)) return null
  const mark = decimalMark(written.flatMap(cell => (cell ? [cell.digits] : [])))
  const values = written.map(cell => (cell ? numericValue(cell, mark) : null))
  // Written in two ways: nobody knows which one is right.
  return values.some(Number.isNaN) ? null : values
}

/** The rows of a table as Excel wants them: its numbers can be added there. */
export function toCells(rows: readonly (readonly string[])[], hasHead: boolean): Cell[][] {
  const body = hasHead ? rows.slice(1) : rows
  const width = Math.max(0, ...rows.map(row => row.length))
  const columns = Array.from({length: width}, (_, index) => {
    const cells = body.map(row => row[index] ?? '')
    const values = readColumn(cells)
    const decimals = values?.reduce((most: number, value) => Math.max(most, decimalsOf(value)), 0)
    return {values, decimals: Math.min(MAX_DECIMALS, decimals ?? 0)}
  })
  return rows.map((row, index) =>
    row.map((text, column): Cell => {
      const place = hasHead ? index - 1 : index
      const {values = null, decimals = 0} = columns[column] ?? {}
      const value = place < 0 ? null : values?.[place]
      if (typeof value !== 'number') return {kind: 'text', text}
      return excelNumber(value, text, decimals)
    }),
  )
}

/** `decimals` are the ones of its column, so all of them line up. */
function excelNumber(value: number, text: string, decimals: number): Cell {
  const {before = '', after = ''} = split(text) ?? {}
  const isPercent = after === '%'
  const digits = `#,##0${decimals ? `.${'0'.repeat(decimals)}` : ''}`
  if (isPercent)
    return {kind: 'number', value: value / 100, format: `${digits.replace('#,##', '')}%`}
  const quoted = (mark: string) => (mark ? `"${mark}"` : '')
  const isGrouped = /[.,]\d{3}/.test(text) || before || after
  return {
    kind: 'number',
    value,
    format: `${quoted(before)}${isGrouped ? digits : digits.replace('#,##', '')}${quoted(after)}`,
  }
}

function decimalsOf(value: number | null): number {
  return value === null ? 0 : (String(value).split('.')[1]?.length ?? 0)
}
