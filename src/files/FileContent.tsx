/** What is inside a file, by its format. */
import {useEffect} from 'react'
import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import {copy} from '../copy.ts'
import {parseCsv} from '../lib/csv.ts'
import {extensionOf, useObjectUrl} from '../lib/files.ts'
import {formatOf, MIME_TYPES} from './formats.ts'
import {ImageViewer} from './ImageViewer.tsx'
import {PageViewer} from './PageViewer.tsx'
import {TableViewer} from './TableViewer.tsx'

export function FileContent({
  path,
  content,
  onMeasure,
  onMark,
}: {
  path: string
  content: ArrayBuffer
  /** Tells what is only known once it is open. */
  onMeasure: (measure: string) => void
  /** The person marked a part of a picture. */
  onMark?: ((marked: Blob) => void) | undefined
}) {
  const extension = extensionOf(path)
  const format = formatOf(path)
  if (format === 'image') {
    return (
      <ImageViewer
        content={content}
        type={MIME_TYPES[extension] ?? ''}
        onMeasure={onMeasure}
        onMark={onMark}
      />
    )
  }
  if (format === 'pdf') return <PdfContent content={content} />
  const text = new TextDecoder().decode(content)
  switch (format) {
    case 'html':
      return <PageViewer html={text} path={path} />
    case 'table': {
      const [columns = [], ...rows] = parseCsv(text, extension === 'tsv' ? '\t' : null)
      return (
        <>
          <RowCount count={rows.length} onMeasure={onMeasure} />
          <TableViewer columns={columns} rows={rows} />
        </>
      )
    }
    case 'markdown':
      return (
        <div className="prose-chat selectable min-h-0 flex-1 overflow-auto px-5 pt-4 pb-8 text-sm leading-relaxed">
          <Markdown remarkPlugins={[remarkGfm]} disallowedElements={['img', 'a']} unwrapDisallowed>
            {text}
          </Markdown>
        </div>
      )
    default:
      return (
        <pre className="selectable min-h-0 flex-1 overflow-auto px-4 pt-3 pb-6 font-mono text-xs leading-5 whitespace-pre-wrap">
          {text}
        </pre>
      )
  }
}

/** Says it at the foot of the file. */
function RowCount({count, onMeasure}: {count: number; onMeasure: (measure: string) => void}) {
  useEffect(() => onMeasure(copy.panel.rows(count)), [count, onMeasure])
  return null
}

function PdfContent({content}: {content: ArrayBuffer}) {
  const url = useObjectUrl(content, 'application/pdf')
  return url ? <iframe title={copy.common.preview} src={url} className="min-h-0 flex-1" /> : null
}
