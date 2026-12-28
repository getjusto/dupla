import {Undo2} from 'lucide-react'
import {Button} from '../components/Button.tsx'
import {FileIcon} from '../components/FileIcon.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useFileActions} from '../files/fileActions.ts'
import {fileName} from '../lib/files.ts'
import {useResults} from '../lib/resultsStore.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'

const MAX_ROWS = 4

/** The files the assistant deleted in an answer, while they aren't back. */
export function RemovedFiles({paths}: {paths: string[]}) {
  const {recover} = useFileActions()
  const results = useResults()
  const gone = paths.filter(path => !results?.some(file => file.path === path))
  if (!results || !gone.length) return null
  const shown = gone.length > MAX_ROWS + 1 ? gone.slice(0, MAX_ROWS) : gone
  return (
    <section className="mt-3 flex w-full max-w-md flex-col self-start rounded-xl border border-border bg-card p-1.5 text-sm">
      <div className="flex min-h-7 items-center gap-2 pl-1.5">
        <h3 className="min-w-0 flex-1 truncate text-xs text-muted-foreground tabular-nums">
          {copy.chat.removedFiles(gone.length)}
        </h3>
        <Button icon={<Undo2 className="size-3.5" />} onClick={() => recover(gone)}>
          {copy.chat.recover}
        </Button>
      </div>
      <ul role="list">
        {shown.map(path => (
          <li key={path}>
            <ContextMenu
              isPart
              items={
                <MenuItem icon={<Undo2 className="size-4" />} onSelect={() => recover([path])}>
                  {copy.chat.recover}
                </MenuItem>
              }
            >
              <div className="flex items-center gap-2.5 rounded-lg p-1.5 text-muted-foreground data-[state=open]:bg-canvas">
                <FileIcon path={path} />
                <span className="min-w-0 truncate line-through decoration-zinc-400">
                  {fileName(path)}
                </span>
              </div>
            </ContextMenu>
          </li>
        ))}
      </ul>
      {gone.length > shown.length ? (
        <p className="px-2 py-1 text-xs text-muted-foreground">
          {copy.views.more(gone.length - shown.length)}
        </p>
      ) : null}
    </section>
  )
}
