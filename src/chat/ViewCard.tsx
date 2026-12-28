import {
  ArrowLeftRight,
  ArrowRight,
  ChartColumn,
  ChevronRight,
  File,
  Globe,
  Table2,
} from 'lucide-react'
import {type ReactNode, useContext} from 'react'
import {FileHandle} from '../components/FileHandle.tsx'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {copy} from '../copy.ts'
import {kindOf} from '../files/formats.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {ViewItems} from '../menus/ViewItems.tsx'
import type {View} from '../types/index.ts'
import {ChatContext} from './chatContext.ts'

const ICONS: Record<View['kind'], ReactNode> = {
  website: <Globe className="size-4" />,
  table: <Table2 className="size-4" />,
  comparison: <ArrowLeftRight className="size-4" />,
  report: <ChartColumn className="size-4" />,
  file: <File className="size-4" />,
}
/** The start of what is inside. The rest is beside the chat. */
const SHOWN_METRICS = 3
const SHOWN_ROWS = 3

/** Something the assistant made, with enough of it to not have to open it. */
export function ViewCard({id, view}: {id: string; view: View}) {
  const {openView, openFile} = useContext(ChatContext)
  const card = (
    <button
      type="button"
      onClick={() => (view.kind === 'file' ? openFile(view.path) : openView(id, view))}
      className="group flex w-full max-w-md flex-col self-start overflow-hidden rounded-xl border border-border bg-card text-left text-sm transition-[border-color,box-shadow] hover:border-zinc-950/20 hover:shadow-card"
    >
      <span className="flex w-full items-center gap-3 p-2.5 pr-3">
        {view.kind === 'file' ? (
          <FileThumbnail path={view.path} />
        ) : (
          <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-canvas text-muted-foreground">
            {ICONS[view.kind]}
          </span>
        )}
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate font-medium">{view.title}</span>
          <span className="truncate text-xs text-muted-foreground">{describe(view)}</span>
        </span>
        <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
      </span>
      <Preview view={view} />
    </button>
  )
  if (view.kind === 'file') return <FileHandle path={view.path}>{card}</FileHandle>
  return (
    <ContextMenu isPart items={<ViewItems view={view} onOpen={() => openView(id, view)} />}>
      {card}
    </ContextMenu>
  )
}

function describe(view: View): string {
  switch (view.kind) {
    case 'website':
      return view.url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, '')
    case 'file':
      return kindOf(view.path)
    case 'report':
      return copy.views.report
    case 'table':
      return copy.panel.rows(view.rows.length)
    case 'comparison':
      return copy.views.changes(view.rows.length)
  }
}

function Preview({view}: {view: View}) {
  if (view.kind === 'report' && view.metrics.length) {
    return (
      <span className="flex w-full divide-x divide-border border-t border-border tabular-nums">
        {view.metrics.slice(0, SHOWN_METRICS).map(({label, value, change}) => (
          <span key={label} className="flex min-w-0 flex-1 flex-col px-3 py-2.5">
            <span className="truncate text-xs text-muted-foreground">{label}</span>
            <span className="truncate font-semibold">{value}</span>
            {change ? (
              <span className="truncate text-xs text-muted-foreground">{change}</span>
            ) : null}
          </span>
        ))}
      </span>
    )
  }
  if (view.kind === 'comparison') {
    const rest = view.rows.length - SHOWN_ROWS
    return (
      <span className="flex w-full flex-col gap-1.5 border-t border-border px-3 py-2.5 tabular-nums">
        {view.rows.slice(0, SHOWN_ROWS).map(({name, before, after}) => (
          <span key={name} className="flex items-center gap-2">
            <span className="min-w-0 flex-1 truncate">{name}</span>
            <span className="max-w-[30%] truncate text-muted-foreground">{before}</span>
            <ArrowRight className="size-3 shrink-0 text-muted-foreground" />
            <span className="max-w-[30%] truncate font-medium">{after}</span>
          </span>
        ))}
        {rest > 0 ? (
          <span className="text-xs text-muted-foreground">{copy.views.more(rest)}</span>
        ) : null}
      </span>
    )
  }
  return null
}
