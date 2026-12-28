import {
  ArrowDown,
  ArrowUp,
  Copy,
  FileSpreadsheet,
  MessageSquarePlus,
  Rows3,
  SquareDashed,
  Table2,
  Undo2,
} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useFileActions} from '../files/fileActions.ts'
import {useApp} from '../lib/appState.ts'
import {tabbed} from '../lib/tableText.ts'
import {useAskAbout} from './askAbout.ts'
import {useAfterMenu} from './ContextMenu.tsx'
import {copyText} from './clipboard.ts'

const ICON = 'size-4'

/** What can be done with a table, and with the cell of it that is under the pointer. */
export function TableItems({
  target,
  columns,
  rows,
  onSort,
  isSorted = false,
}: {
  target: Element
  columns: string[]
  /** In the order they are seen. */
  rows: string[][]
  /** `null` leaves it as it came. */
  onSort?: (order: {column: number; isDescending: boolean} | null) => void
  isSorted?: boolean
}) {
  const {chat} = useApp()
  const {saveWorkbook} = useFileActions()
  const ask = useAskAbout()
  const after = useAfterMenu()
  const cell = target.closest<HTMLTableCellElement>('td,th')
  const line = cell?.closest('tr')
  const column = cell?.cellIndex ?? -1
  // The names of the columns are apart, in `thead`.
  const row = line?.closest('tbody') ? rows[line.sectionRowIndex] : undefined
  const text = (row ?? columns)[column]
  return (
    <>
      {text ? (
        <MenuItem icon={<SquareDashed className={ICON} />} onSelect={() => copyText(text)}>
          {copy.menu.copyCell}
        </MenuItem>
      ) : null}
      {row ? (
        <MenuItem icon={<Rows3 className={ICON} />} onSelect={() => copyText(tabbed([row]))}>
          {copy.menu.copyRow}
        </MenuItem>
      ) : null}
      {column >= 0 ? (
        <MenuItem
          icon={<Rows3 className={`${ICON} rotate-90`} />}
          onSelect={() => copyText(tabbed([columns, ...rows].map(row => [row[column] ?? ''])))}
        >
          {copy.menu.copyColumn}
        </MenuItem>
      ) : null}
      <MenuItem
        icon={text ? <Table2 className={ICON} /> : <Copy className={ICON} />}
        onSelect={() => copyText(tabbed([columns, ...rows]))}
      >
        {copy.menu.copyTable}
      </MenuItem>
      <MenuItem
        icon={<FileSpreadsheet className={ICON} />}
        onSelect={() => {
          const name = chat?.title ?? copy.files.kinds.table
          saveWorkbook(name, [{name, hasHead: true, rows: [columns, ...rows]}])
        }}
      >
        {copy.menu.saveAsExcel}
      </MenuItem>
      {row && ask ? (
        <MenuItem
          icon={<MessageSquarePlus className={ICON} />}
          onSelect={() => after(() => ask.run(row.filter(Boolean).join(' · ')))}
        >
          {copy.menu.askAboutRow}
        </MenuItem>
      ) : null}
      {onSort && column >= 0 ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={<ArrowUp className={ICON} />}
            onSelect={() => onSort({column, isDescending: false})}
          >
            {copy.menu.sortUp}
          </MenuItem>
          <MenuItem
            icon={<ArrowDown className={ICON} />}
            onSelect={() => onSort({column, isDescending: true})}
          >
            {copy.menu.sortDown}
          </MenuItem>
          {isSorted ? (
            <MenuItem icon={<Undo2 className={ICON} />} onSelect={() => onSort(null)}>
              {copy.menu.sortNone}
            </MenuItem>
          ) : null}
        </>
      ) : null}
    </>
  )
}
