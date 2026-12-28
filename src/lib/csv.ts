/** Reads a CSV as rows of cells. `separator: null` finds it: Excel uses `;` in Spanish. */
export function parseCsv(text: string, separator: string | null): string[][] {
  const source = text.replace(/^\uFEFF/, '')
  const firstLine = source.slice(0, source.search(/\r?\n|$/))
  const mark = separator ?? (firstLine.split(';').length > firstLine.split(',').length ? ';' : ',')
  const rows: string[][] = []
  let row: string[] = []
  let cell = ''
  let isQuoted = false
  for (let index = 0; index < source.length; index++) {
    const character = source[index]
    if (isQuoted) {
      if (character !== '"') cell += character
      else if (source[index + 1] === '"') {
        cell += '"'
        index++
      } else isQuoted = false
    } else if (character === '"') isQuoted = true
    else if (character === mark) {
      row.push(cell)
      cell = ''
    } else if (character === '\n') {
      row.push(cell)
      rows.push(row)
      row = []
      cell = ''
    } else if (character !== '\r') cell += character
  }
  if (cell || row.length) rows.push([...row, cell])
  return rows.filter(cells => cells.some(value => value.trim()))
}
