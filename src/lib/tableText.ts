/** Tables as text, to take them to other programs. */

/** As Excel, Numbers and Google Sheets take it when it is pasted. */
export function tabbed(rows: readonly (readonly string[])[]): string {
  return rows.map(row => row.map(cell => cell.replace(/\s+/g, ' ')).join('\t')).join('\n')
}
