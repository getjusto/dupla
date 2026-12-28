import {useContext} from 'react'
import {FileHandle} from '../components/FileHandle.tsx'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {copy} from '../copy.ts'
import {fileName, isFolder} from '../lib/files.ts'
import {useResults} from '../lib/resultsStore.ts'
import {ChatContext} from './chatContext.ts'

const MAX_SHOWN = 6

/** What the assistant is leaving in the files while it works, as soon as it is there. */
export function LiveFiles({since}: {since: number}) {
  const {openFile, openFiles} = useContext(ChatContext)
  const files = useResults()?.filter(({path, modifiedAt}) => modifiedAt >= since && !isFolder(path))
  if (!files?.length) return null
  const shown = files.slice(0, MAX_SHOWN)
  return (
    <section aria-label={copy.chat.liveFiles} className="flex flex-col gap-1.5 px-1 pt-1">
      <h3 className="text-xs text-muted-foreground tabular-nums">{copy.chat.liveFiles}</h3>
      <ul role="list" className="flex flex-wrap items-center gap-1.5">
        {shown.map(({path, modifiedAt}) => (
          <li key={path} className="animate-enter">
            <FileHandle path={path}>
              <button
                type="button"
                title={fileName(path)}
                aria-label={fileName(path)}
                onClick={() => openFile(path)}
                className="flex size-16 rounded-lg bg-canvas ring-1 ring-zinc-950/5 transition-shadow hover:ring-zinc-950/20"
              >
                <FileThumbnail path={path} version={modifiedAt} size="tile" />
              </button>
            </FileHandle>
          </li>
        ))}
        {files.length > shown.length ? (
          <li>
            <button
              type="button"
              onClick={() => openFiles()}
              className="h-16 rounded-lg px-3 text-sm text-muted-foreground tabular-nums hover:bg-canvas hover:text-foreground"
            >
              +{files.length - shown.length}
            </button>
          </li>
        ) : null}
      </ul>
    </section>
  )
}
