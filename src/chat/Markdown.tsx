import {Copy, PanelRight} from 'lucide-react'
import {type ComponentProps, memo, useContext, useEffect, useRef, useState} from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import {CopyButton} from '../components/CopyButton.tsx'
import {FileChip} from '../components/FileChip.tsx'
import {FileHandle} from '../components/FileHandle.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {fileName, useImageUrl} from '../lib/files.ts'
import {RESULTS} from '../lib/references.ts'
import {useResults} from '../lib/resultsStore.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import {LinkItems} from '../menus/LinkItems.tsx'
import {TableItems} from '../menus/TableItems.tsx'
import {ChatContext} from './chatContext.ts'

/** Text written by an assistant or a provider. Its links open beside the chat. */
export const Markdown = memo(function Markdown({
  text,
  className = '',
}: {
  text: string
  className?: string
}) {
  return (
    <div className={`prose-chat selectable leading-relaxed wrap-anywhere ${className}`}>
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        // Paths of the workspace aren't addresses: each component decides what to do with them.
        urlTransform={url => url}
        components={{a: Link, img: Picture, table: WideTable, pre: CodeBlock, code: Code}}
      >
        {text}
      </ReactMarkdown>
    </div>
  )
})

function cellsOf(row: HTMLTableRowElement): string[] {
  return [...row.cells].map(cell => cell.textContent)
}

/** A table can be wider than the chat: it moves on its own. */
function WideTable({children}: ComponentProps<'table'>) {
  return (
    <ContextMenu
      isPart
      items={({target}) => {
        const table = target.closest('table')
        const [columns = [], ...rows] = [...(table?.rows ?? [])].map(cellsOf)
        return table && <TableItems target={target} columns={columns} rows={rows} />
      }}
    >
      <div className="overflow-x-auto">
        <table>{children}</table>
      </div>
    </ContextMenu>
  )
}

function CodeBlock({children}: ComponentProps<'pre'>) {
  const block = useRef<HTMLPreElement>(null)
  const [text, setText] = useState('')
  useEffect(() => setText(block.current?.textContent ?? ''), [])
  return (
    <ContextMenu
      isPart
      items={
        <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(text)}>
          {copy.menu.copyCode}
        </MenuItem>
      }
    >
      <div className="group/code relative">
        <pre ref={block}>{children}</pre>
        <CopyButton
          text={text}
          className="absolute top-2 right-2 bg-card opacity-0 shadow-xs ring-1 ring-zinc-950/10 group-focus-within/code:opacity-100 group-hover/code:opacity-100 hover:bg-accent"
        />
      </div>
    </ContextMenu>
  )
}

/** The name of a file, alone and with a known ending. */
const FILE = /^[^\s:*?"<>|]+\.(csv|tsv|xlsx|md|txt|json|html|pdf|png|jpe?g|webp|gif|svg|docx)$/i

/** One of the files of the person, by its path or only by its name, as assistants write it. */
function useNamedFile(text: string): string | null {
  const files = useResults()
  if (!text.includes('.')) return null
  const paths = files?.map(({path}) => path) ?? []
  const named = paths.filter(path => fileName(path) === text)
  return (
    paths.find(path => path === text || path === `${RESULTS}/${text}`) ??
    // Two with the same name: it isn't known which one.
    (named.length === 1 ? (named[0] ?? null) : null)
  )
}

/** The files that the assistant names open with a click, as if they were links. */
function Code({children, className}: ComponentProps<'code'>) {
  const {openFile} = useContext(ChatContext)
  const text = typeof children === 'string' ? children : ''
  const named = useNamedFile(text)
  const path = useWorkspacePath(FILE.test(text) ? text : undefined)
  if (named) return <FileChip path={named} onOpen={() => openFile(named)} />
  if (!path) return <code className={className}>{children}</code>
  return (
    <ContextMenu
      isPart
      items={
        <MenuItem icon={<PanelRight className="size-4" />} onSelect={() => openFile(path)}>
          {copy.menu.open}
        </MenuItem>
      }
    >
      <button type="button" title={path} onClick={() => openFile(path)} className="file-link">
        {children}
      </button>
    </ContextMenu>
  )
}

/** A path in the folder of the workspace, also if it was written whole. */
function useWorkspacePath(address: string | undefined): string | null {
  const {folder} = useWorkspace()
  if (!address || /^[a-z][a-z\d+.-]*:/i.test(address) || address.startsWith('#')) return null
  let path = address
  try {
    path = decodeURIComponent(address)
  } catch {
    // It has a `%` of its own.
  }
  path = path.replace(/:\d+(-\d+)?$/, '')
  if (path.startsWith(`${folder}/`)) return path.slice(folder.length + 1)
  return path.startsWith('/') ? null : path.replace(/^\.\//, '')
}

function Link({href, children}: ComponentProps<'a'>) {
  const {openFile, openPage} = useContext(ChatContext)
  const path = useWorkspacePath(href)
  const named = useNamedFile(path ?? '')
  if (named && typeof children === 'string' && /\.\w+$/.test(children)) {
    return <FileChip path={named} onOpen={() => openFile(named)} />
  }
  const isPage = !path && /^https?:/.test(href ?? '')
  return (
    <ContextMenu isPart items={isPage && href ? <LinkItems url={href} /> : null}>
      <a
        href={href}
        title={path ?? href}
        onClick={event => {
          event.preventDefault()
          if (path) openFile(path)
          else if (href && isPage) openPage(href)
          else if (href && /^(mailto|tel):/.test(href)) app.openWeb(href)
        }}
      >
        {children}
      </a>
    </ContextMenu>
  )
}

/** Only files of the workspace: an address could tell someone that the message was read. */
function Picture({src, alt}: ComponentProps<'img'>) {
  const {openFile} = useContext(ChatContext)
  const path = useWorkspacePath(typeof src === 'string' ? src : undefined)
  const url = useImageUrl(path)

  if (!path || !url) return <span className="text-muted-foreground">{alt}</span>
  return (
    <FileHandle path={path} className="w-fit">
      <button type="button" onClick={() => openFile(path)} className="cursor-zoom-in">
        <img src={url} alt={alt ?? ''} draggable={false} />
      </button>
    </FileHandle>
  )
}
