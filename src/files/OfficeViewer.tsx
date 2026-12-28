import {type ReactNode, useEffect, useState} from 'react'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {copy} from '../copy.ts'
import {app, toAppError} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import type {AppError, Sheet} from '../types/index.ts'
import {PageFrame} from './PageFrame.tsx'
import {TableViewer} from './TableViewer.tsx'

export interface OfficeFile {
  path: string
  /** When it changed: it is read again. */
  modifiedAt: number | undefined
  /** How it was before, or `null` for how it is now. */
  version: string | null
  onMeasure: (measure: string) => void
  /** Instead of what is inside, if it can't be read. */
  fallback: ReactNode
}

/** What the app reads of a file, again each time it changes. */
function useReading<T>(
  read: (workspaceId: string, path: string, version: string | null) => Promise<T>,
  {path, modifiedAt, version}: OfficeFile,
) {
  const {id} = useWorkspace()
  const [content, setContent] = useState<T | null>(null)
  const [error, setError] = useState<AppError | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another change has other content
  useEffect(() => {
    let isCurrent = true
    read(id, path, version).then(
      content => {
        if (!isCurrent) return
        setContent(() => content)
        setError(null)
      },
      failure => isCurrent && setError(toAppError(failure)),
    )
    return () => {
      isCurrent = false
    }
  }, [read, id, path, version, modifiedAt])
  return {content, error}
}

function Failed({error, fallback}: {error: AppError; fallback: ReactNode}) {
  // It isn't really of that type, or it has a password: its own program knows.
  if (error.code === 'notFound') return fallback
  return (
    <div className="p-4">
      <ErrorNotice error={error} />
    </div>
  )
}

/** A workbook of Excel, with its sheets at the foot as there. */
export function SheetsViewer(file: OfficeFile) {
  const {content: sheets, error} = useReading(app.readSheets, file)
  const [position, setPosition] = useState(0)
  const sheet = sheets?.[Math.min(position, sheets.length - 1)]
  const {onMeasure, fallback} = file
  useEffect(() => {
    if (!sheet) return
    // Without the names of the columns.
    const [read, all] = [sheet.rows.length - 1, sheet.rowCount - 1]
    onMeasure(read < all ? copy.files.foundRows(read, all) : copy.panel.rows(Math.max(0, all)))
  }, [sheet, onMeasure])
  if (error) return <Failed error={error} fallback={fallback} />
  if (!sheets) return <div className="flex-1" />
  if (!sheet) return fallback
  const [columns = [], ...rows] = sheet.rows
  return (
    <>
      <TableViewer key={sheet.name} columns={columns} rows={rows} />
      {sheets.length > 1 ? (
        <div
          role="tablist"
          aria-label={copy.files.sheets}
          className="flex h-9 shrink-0 items-center gap-1 overflow-x-auto border-t border-border/70 px-2 [scrollbar-width:none]"
        >
          {sheets.map(({name}: Sheet) => (
            <button
              key={name}
              type="button"
              role="tab"
              aria-selected={name === sheet.name}
              onClick={event => {
                setPosition(sheets.findIndex(other => other.name === name))
                event.currentTarget.scrollIntoView({block: 'nearest', inline: 'nearest'})
              }}
              className="h-6.5 max-w-44 shrink-0 truncate rounded-md px-2.5 text-xs text-muted-foreground hover:text-foreground aria-selected:bg-canvas aria-selected:font-medium aria-selected:text-foreground"
            >
              {name}
            </button>
          ))}
        </div>
      ) : null}
    </>
  )
}

/** A document of Word. */
export function DocumentViewer(file: OfficeFile) {
  const {content: page, error} = useReading(app.readDocument, file)
  if (error) return <Failed error={error} fallback={file.fallback} />
  return page === null ? <div className="flex-1" /> : <PageFrame html={page} isPaper />
}
