import {ArrowUpRight, Download} from 'lucide-react'
import {useContext} from 'react'
import {IconButton} from '../components/Button.tsx'
import {FileHandle} from '../components/FileHandle.tsx'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {copy} from '../copy.ts'
import {useFileActions} from '../files/fileActions.ts'
import {formatOf} from '../files/formats.ts'
import {fileName} from '../lib/files.ts'
import {parentOf} from '../lib/references.ts'
import {folderNames} from '../lib/results.ts'
import {useResults} from '../lib/resultsStore.ts'
import {ChatContext} from './chatContext.ts'
import type {MadeFile} from './turns.ts'

const MAX_PICTURES = 4
const MAX_ROWS = 4

/** What is judged by looking at it goes as a picture. */
function isSeen({path}: MadeFile): boolean {
  return ['image', 'video', 'html'].includes(formatOf(path))
}

/** The first ones. The last one goes in the place of the button that shows one more. */
function start<T>(items: T[], max: number): T[] {
  return items.length > max + 1 ? items.slice(0, max) : items
}

/** The folder that has all of them. */
function commonFolder(paths: string[]): string {
  const [first = '', ...rest] = paths.map(path => `${parentOf(path)}/`)
  const steps = first.split('/').slice(0, -1)
  while (steps.length > 1 && !rest.every(path => path.startsWith(`${steps.join('/')}/`)))
    steps.pop()
  return steps.join('/')
}

/** The files the assistant left with an answer, even if it doesn't name them. */
export function MadeFiles({files}: {files: MadeFile[]}) {
  const {openFile, openFiles: open} = useContext(ChatContext)
  const openFiles = () => open(commonFolder(files.map(({path}) => path)))
  const {download} = useFileActions()
  const pictures = files.filter(isSeen)
  const rows = files.filter(file => !isSeen(file))
  const shownPictures = pictures.slice(0, MAX_PICTURES)
  const morePictures = pictures.length - shownPictures.length
  const shownRows = start(rows, MAX_ROWS)
  const moreRows = rows.length - shownRows.length
  return (
    <section className="mt-3 flex w-full max-w-md flex-col self-start rounded-xl border border-border bg-card p-1.5 text-sm">
      <div className="flex h-7 items-center pr-0.5 pl-1.5">
        <h3 className="min-w-0 flex-1 truncate text-xs text-muted-foreground tabular-nums">
          {copy.chat.madeFiles(files.length)}
        </h3>
        <IconButton
          label={files.length > 1 ? copy.files.downloadAll : copy.files.download}
          onClick={() => download(files.map(({path}) => path))}
        >
          <Download className="size-4" />
        </IconButton>
        <IconButton label={copy.chat.seeInFiles} onClick={openFiles}>
          <ArrowUpRight className="size-4" />
        </IconButton>
      </div>
      {shownPictures.length ? (
        <ul role="list" className={`grid gap-1.5 p-1 ${pictures.length > 1 ? 'grid-cols-2' : ''}`}>
          {shownPictures.map((file, index) => {
            const isLast = index === shownPictures.length - 1 && morePictures > 0
            return (
              <li key={file.path}>
                <Picture
                  file={file}
                  isAlone={pictures.length === 1}
                  more={isLast ? morePictures : 0}
                  onOpen={() => (isLast ? openFiles() : openFile(file.path))}
                />
              </li>
            )
          })}
        </ul>
      ) : null}
      {shownRows.length ? (
        <ul role="list">
          {shownRows.map(file => (
            <li key={file.path}>
              <Row file={file} onOpen={() => openFile(file.path)} />
            </li>
          ))}
        </ul>
      ) : null}
      {moreRows > 0 ? (
        <button
          type="button"
          onClick={openFiles}
          className="rounded-lg px-2 py-1.5 text-left text-xs text-muted-foreground hover:bg-canvas hover:text-foreground"
        >
          {copy.chat.seeAllFiles(moreRows)}
        </button>
      ) : null}
    </section>
  )
}

/** When it changed: its picture is drawn again. */
function useVersion(path: string): number | undefined {
  return useResults()?.find(file => file.path === path)?.modifiedAt
}

function Picture({
  file: {path, isUpdate},
  isAlone,
  more,
  onOpen,
}: {
  file: MadeFile
  isAlone: boolean
  /** The ones that aren't shown, over the last one. */
  more: number
  onOpen: () => void
}) {
  const version = useVersion(path)
  return (
    <FileHandle path={path}>
      <button
        type="button"
        title={fileName(path)}
        onClick={onOpen}
        className="flex w-full flex-col gap-1 rounded-lg text-left"
      >
        <span
          className={`relative flex w-full items-center justify-center overflow-hidden rounded-lg bg-canvas ring-1 ring-zinc-950/5 transition-shadow hover:ring-zinc-950/20 ${isAlone ? 'h-60' : 'h-40'}`}
        >
          <FileThumbnail path={path} size="tile" {...(version && {version})} />
          {more ? (
            <span className="absolute inset-0 flex items-center justify-center bg-zinc-950/55 text-lg font-medium text-white tabular-nums">
              +{more}
            </span>
          ) : null}
        </span>
        <span className="flex min-w-0 gap-1.5 px-0.5 text-xs">
          <span className="truncate">{more ? copy.chat.seeInFiles : fileName(path)}</span>
          {isUpdate && !more ? <Updated /> : null}
        </span>
      </button>
    </FileHandle>
  )
}

function Row({file: {path, isUpdate}, onOpen}: {file: MadeFile; onOpen: () => void}) {
  const version = useVersion(path)
  return (
    <FileHandle path={path}>
      <button
        type="button"
        title={fileName(path)}
        onClick={onOpen}
        className="flex w-full items-center gap-2.5 rounded-lg p-1.5 text-left hover:bg-canvas"
      >
        <FileThumbnail path={path} size="small" {...(version && {version})} />
        <span className="min-w-0 truncate">{fileName(path)}</span>
        {isUpdate ? <Updated /> : null}
        <span className="ml-auto min-w-0 shrink truncate pr-1 text-xs text-muted-foreground">
          {folderNames(path).join(' / ')}
        </span>
      </button>
    </FileHandle>
  )
}

function Updated() {
  return <span className="shrink-0 text-xs text-muted-foreground">· {copy.chat.updatedFile}</span>
}
