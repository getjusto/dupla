import {Copy, FileSpreadsheet, PanelRight} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {FileMenuItems} from '../files/FileMenu.tsx'
import {type TableSheet, useFileActions} from '../files/fileActions.ts'
import {tabbed} from '../lib/tableText.ts'
import {viewDocument} from '../print/documents.tsx'
import type {View} from '../types/index.ts'
import {copyText} from './clipboard.ts'
import {LinkItems} from './LinkItems.tsx'
import {PrintItems} from './PrintItems.tsx'

type Report = Extract<View, {kind: 'report'}>

/** Each part of a report in a sheet of its own. */
function reportSheets({title, metrics, chart, table}: Report): TableSheet[] {
  const sheets = [
    {
      name: copy.views.report,
      hasHead: false,
      rows: metrics.map(({label, value, change}) => [label, value, ...(change ? [change] : [])]),
    },
    {name: chart?.title ?? '', hasHead: false, rows: chart?.points.map(chartRow) ?? []},
    {name: title, hasHead: true, rows: table ? [table.columns, ...table.rows] : []},
  ]
  return sheets.filter(({rows}) => rows.length)
}

export function chartRow({
  label,
  text,
  value,
}: NonNullable<Report['chart']>['points'][number]): string[] {
  return [label, text ?? value.toLocaleString('es')]
}

/** What something the assistant showed has inside. */
export function sheetsOf(view: Exclude<View, {kind: 'website' | 'file'}>): TableSheet[] {
  switch (view.kind) {
    case 'table':
      return [{name: view.title, hasHead: true, rows: [view.columns, ...view.rows]}]
    case 'comparison': {
      const rows = view.rows.map(({name, before, after}) => [name, before, after])
      const head = [copy.panel.name, copy.panel.before, copy.panel.after]
      return [{name: view.title, hasHead: true, rows: [head, ...rows]}]
    }
    case 'report':
      return reportSheets(view)
  }
}

/** What can be done with something the assistant showed. */
export function ViewItems({
  view,
  onOpen,
}: {
  view: View
  /** Without it, it is already on the screen. */
  onOpen?: () => void
}) {
  if (view.kind === 'website') return <LinkItems url={view.url} />
  if (view.kind === 'file') return <FileMenuItems paths={[view.path]} isOpen={!onOpen} />
  return (
    <>
      {onOpen ? (
        <MenuItem icon={<PanelRight className="size-4" />} onSelect={onOpen}>
          {copy.menu.open}
        </MenuItem>
      ) : null}
      {onOpen ? <MenuSeparator /> : null}
      <DataItems name={view.title} sheets={sheetsOf(view)} />
      <PrintItems
        name={view.title}
        make={() => viewDocument(view)}
        {...(!onOpen && {keys: '⌘P'})}
      />
    </>
  )
}

/** To take what the assistant showed to another program, or to have it with the files. */
export function DataItems({name, sheets}: {name: string; sheets: TableSheet[]}) {
  const {saveWorkbook} = useFileActions()
  // One after the other, as sheets of paper on a table.
  const rows = sheets.flatMap(({rows}, index) => (index ? [[''], ...rows] : rows))
  return (
    <>
      <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(tabbed(rows))}>
        {copy.menu.copyData}
      </MenuItem>
      <MenuItem
        icon={<FileSpreadsheet className="size-4" />}
        onSelect={() => saveWorkbook(name, sheets)}
      >
        {copy.menu.saveAsExcel}
      </MenuItem>
    </>
  )
}
