import {Ellipsis} from 'lucide-react'
import {memo, useContext} from 'react'
import {Button, IconButton} from '../components/Button.tsx'
import {Menu} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {ViewItems} from '../menus/ViewItems.tsx'
import {ReportView} from '../panel/ReportView.tsx'
import {ComparisonTable, DataTable} from '../panel/tables.tsx'
import type {View} from '../types/index.ts'
import {ChatContext} from './chatContext.ts'

type Data = Extract<View, {kind: 'table' | 'comparison' | 'report'}>

/** The longest table that is whole in the chat: a click isn't worth it for a few more rows. */
const MAX_ROWS = 15
/** What the chat has of a longer one. */
const FIRST_ROWS = 10

function rowCount(view: Data): number {
  return (view.kind === 'report' ? view.table?.rows.length : view.rows.length) ?? 0
}

/** A table, a comparison or a report, read in the chat. A long one can be opened beside it. */
export const ShownData = memo(function ShownData({id, view}: {id: string; view: Data}) {
  const {openView} = useContext(ChatContext)
  const open = () => openView(id, view)
  const rows = rowCount(view)
  const isCut = rows > MAX_ROWS
  const items = <ViewItems view={view} onOpen={open} />
  return (
    <ContextMenu isPart items={items}>
      <section
        aria-label={view.title}
        className="flex flex-col rounded-xl border border-border bg-card px-4 pt-2 pb-1.5"
      >
        <div className="flex items-center justify-between gap-3">
          <h3 className="selectable min-w-0 text-sm font-medium text-balance">{view.title}</h3>
          <Menu
            align="end"
            trigger={
              <IconButton label={copy.files.more} className="-mr-2">
                <Ellipsis className="size-4" />
              </IconButton>
            }
          >
            {items}
          </Menu>
        </div>
        <div
          className={`selectable -mx-4 overflow-x-auto px-4 ${isCut ? '' : '[&_tbody>tr:last-child>*]:border-b-0'}`}
        >
          <DataContent view={view} limit={isCut ? FIRST_ROWS : undefined} />
        </div>
        {isCut ? (
          <Button variant="ghost" onClick={open} className="my-1 -ml-2.5 self-start">
            {copy.views.seeRows(rows)}
          </Button>
        ) : null}
      </section>
    </ContextMenu>
  )
})

function DataContent({view, limit}: {view: Data; limit: number | undefined}) {
  switch (view.kind) {
    case 'table':
      return <DataTable columns={view.columns} rows={view.rows} limit={limit} />
    case 'comparison':
      return <ComparisonTable rows={view.rows} limit={limit} />
    case 'report':
      return (
        <ReportView metrics={view.metrics} chart={view.chart} table={view.table} limit={limit} />
      )
  }
}
