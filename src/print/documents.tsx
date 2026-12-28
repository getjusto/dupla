/**
 * What the interface shows, as a page complete by itself: to print it or to save it as PDF. It
 * loads where nothing of the app is, without scripts and without internet
 * (`src-tauri/src/printing.rs`).
 */
import type {ReactNode} from 'react'
import {renderToStaticMarkup} from 'react-dom/server'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import {copy} from '../copy.ts'
import {type Format, formatOf} from '../files/formats.ts'
import {withOwnFiles} from '../files/ownFiles.ts'
import {app} from '../lib/app.ts'
import {parseCsv} from '../lib/csv.ts'
import {extensionOf, fileName} from '../lib/files.ts'
import {readColumn} from '../lib/numbers.ts'
import {ChartPlot} from '../panel/ReportView.tsx'
import type {View} from '../types/index.ts'

const POLICY =
  "default-src 'none'; img-src data:; media-src data:; font-src data:; style-src 'unsafe-inline' data:"

/** Over the styles of the app, which are for a window. */
const PAPER = `
  html, body { height: auto; overflow: visible; background: white; }
  body { font-size: 14px; line-height: 1.6; color: black; -webkit-print-color-adjust: exact; }
  img { max-width: 100%; }
  tr, figure, dl > div { break-inside: avoid; }
  thead { display: table-header-group; }
  h1, h2, h3, h4 { break-after: avoid; }
  pre { white-space: pre-wrap; overflow-wrap: anywhere; }
`

function ownStyles(): string {
  const rules = [...document.styleSheets].flatMap(({cssRules}) => [...cssRules])
  return rules.map(({cssText}) => cssText).join('\n')
}

function documentOf(title: string, content: ReactNode): string {
  const page = (
    <html lang="es">
      <head>
        <meta charSet="utf-8" />
        <meta httpEquiv="Content-Security-Policy" content={POLICY} />
        <title>{title}</title>
        {/* biome-ignore lint/security/noDangerouslySetInnerHtml: the app's own styles */}
        <style dangerouslySetInnerHTML={{__html: ownStyles() + PAPER}} />
      </head>
      <body>{content}</body>
    </html>
  )
  return `<!doctype html>${renderToStaticMarkup(page)}`
}

/** A page that was already one, closed to the internet. */
function closed(html: string): string {
  const page = new DOMParser().parseFromString(html, 'text/html')
  const policy = page.createElement('meta')
  policy.httpEquiv = 'Content-Security-Policy'
  policy.content = POLICY
  page.head.prepend(policy)
  return `<!doctype html>${page.documentElement.outerHTML}`
}

function Title({children}: {children: string}) {
  return <h1 className="mb-5 text-xl font-semibold text-balance">{children}</h1>
}

/** All of its rows, and not only the ones that would be on the screen. */
function Rows({columns, rows}: {columns: string[]; rows: string[][]}) {
  const isNumeric = columns.map((_, column) => readColumn(rows.map(row => row[column] ?? '')))
  const align = (column: number) => (isNumeric[column] ? 'text-right' : 'text-left')
  const cell = 'border-b border-zinc-950/10 py-1.5 pr-4 align-top wrap-anywhere last:pr-0'
  return (
    <table className="w-full text-xs tabular-nums">
      <thead>
        <tr>
          {columns.map((column, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: it is drawn once
            <th key={index} className={`${cell} ${align(index)} font-semibold`}>
              {column}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: it is drawn once
          <tr key={index}>
            {row.map((text, column) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: it is drawn once
              <td key={column} className={`${cell} ${align(column)}`}>
                {text}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  )
}

function ViewBody({view}: {view: Exclude<View, {kind: 'website' | 'file'}>}) {
  switch (view.kind) {
    case 'table':
      return <Rows {...view} />
    case 'comparison':
      return (
        <Rows
          columns={[copy.panel.name, copy.panel.before, copy.panel.after]}
          rows={view.rows.map(({name, before, after}) => [name, before, after])}
        />
      )
    case 'report':
      return (
        <div className="flex flex-col gap-7">
          {view.metrics.length ? (
            <dl className="flex flex-wrap gap-2">
              {view.metrics.map(({label, value, change}) => (
                <div
                  key={label}
                  className="flex flex-1 basis-32 flex-col rounded-xl border border-border px-4 py-3"
                >
                  <dt className="text-xs text-muted-foreground">{label}</dt>
                  <dd className="text-lg font-semibold tabular-nums">{value}</dd>
                  {change ? <dd className="text-xs text-muted-foreground">{change}</dd> : null}
                </div>
              ))}
            </dl>
          ) : null}
          {view.chart ? (
            <figure className="max-w-140">
              <figcaption className="mb-2 text-sm font-medium">{view.chart.title}</figcaption>
              <ChartPlot chart={view.chart} />
            </figure>
          ) : null}
          {view.table ? <Rows {...view.table} /> : null}
        </div>
      )
  }
}

/** Something the assistant showed. */
export function viewDocument(view: Exclude<View, {kind: 'website' | 'file'}>): string {
  return documentOf(
    view.title,
    <>
      <Title>{view.title}</Title>
      <ViewBody view={view} />
    </>,
  )
}

/** Something the assistant wrote. `path` is where its own files are looked for. */
export function textDocument(workspaceId: string, title: string, text: string, path: string) {
  const html = documentOf(
    title,
    <div className="prose-chat">
      <ReactMarkdown remarkPlugins={[remarkGfm]}>{text}</ReactMarkdown>
    </div>,
  )
  return withOwnFiles(html, path, file => app.readFile(workspaceId, file))
}

const PRINTABLE: Format[] = ['image', 'table', 'markdown', 'html', 'text', 'sheets', 'document']

/** The rest is for its own program. */
export function isPrintable(path: string): boolean {
  return PRINTABLE.includes(formatOf(path))
}

export async function fileDocument(workspaceId: string, path: string): Promise<string> {
  const read = (file: string) => app.readFile(workspaceId, file)
  const name = fileName(path)
  const text = async () => new TextDecoder().decode(await read(path))
  switch (formatOf(path)) {
    case 'html':
      return closed(await withOwnFiles(await text(), path, read))
    case 'markdown':
      return textDocument(workspaceId, name, await text(), path)
    case 'document':
      return closed(await app.readDocument(workspaceId, path, null))
    case 'image':
      return withOwnFiles(
        documentOf(name, <img src={encodeURIComponent(name)} alt="" className="mx-auto" />),
        path,
        read,
      )
    case 'sheets': {
      const sheets = await app.readSheets(workspaceId, path, null)
      return documentOf(
        name,
        sheets.map(({name, rows: [columns = [], ...rows]}) => (
          <section key={name} className="mb-8">
            <Title>{name}</Title>
            <Rows columns={columns} rows={rows} />
          </section>
        )),
      )
    }
    case 'table': {
      const separator = extensionOf(path) === 'tsv' ? '\t' : null
      const [columns = [], ...rows] = parseCsv(await text(), separator)
      return documentOf(
        name,
        <>
          <Title>{name}</Title>
          <Rows columns={columns} rows={rows} />
        </>,
      )
    }
    default:
      return documentOf(name, <pre className="font-mono text-xs">{await text()}</pre>)
  }
}
