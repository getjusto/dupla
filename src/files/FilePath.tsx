import {ChevronLeft, ChevronRight, FolderOpen} from 'lucide-react'
import {Fragment} from 'react'
import {IconButton} from '../components/Button.tsx'
import {FileIcon} from '../components/FileIcon.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {useFileDrag} from '../lib/fileDrag.ts'
import {fileName} from '../lib/files.ts'
import {panel} from '../lib/panelStore.ts'
import {RESULTS} from '../lib/references.ts'
import {folderNames, isResult} from '../lib/results.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {FileMenuItems} from './FileMenu.tsx'
import {useFolderDrop} from './useFolderDrop.ts'

/** Where a file or a folder is. Each folder of the way opens. */
export function FilePath({
  chatId,
  path,
  isOpenFile = false,
  isAlone = false,
}: {
  chatId: string
  path: string
  /** It ends in a file: its name can be dragged, as the one of a window of the Mac. */
  isOpenFile?: boolean
  /** Without the way to it. */
  isAlone?: boolean
}) {
  const drag = useFileDrag([path])
  if (!isResult(path) || isAlone) {
    return (
      <p
        className="flex min-w-0 flex-1 cursor-grab items-center gap-2 pl-1.5 text-sm"
        title={copy.files.dragName}
        {...drag}
      >
        <FileIcon path={path} className="size-4 text-muted-foreground" />
        <span className="truncate">{fileName(path)}</span>
      </p>
    )
  }
  if (path === RESULTS)
    return <p className="flex-1 px-1.5 text-sm font-medium">{copy.panel.files}</p>
  const names = [copy.panel.files, ...folderNames(path)]
  const folders = names.map((name, index) => ({
    name,
    path: [RESULTS, ...names.slice(1, index + 1)].join('/'),
  }))
  const parent = folders.at(-1)
  return (
    <nav
      aria-label={copy.panel.files}
      className="@container flex min-w-0 flex-1 items-center text-sm"
    >
      {/* Without space for all the way, only the last step. */}
      {parent ? (
        <ParentButton
          name={parent.name}
          path={parent.path}
          onOpen={() => panel.openFiles(chatId, parent.path)}
        />
      ) : null}
      {folders.map(({name, path}) => (
        <Fragment key={path}>
          <Crumb name={name} path={path} onOpen={() => panel.openFiles(chatId, path)} />
          <ChevronRight
            aria-hidden="true"
            className="hidden size-3.5 shrink-0 text-zinc-400 @2xs:block"
          />
        </Fragment>
      ))}
      {isOpenFile ? (
        <span
          aria-current="page"
          title={copy.files.dragName}
          className="flex h-7 min-w-16 shrink cursor-grab items-center gap-1.5 rounded-lg px-1.5 hover:bg-zinc-950/5"
          {...drag}
        >
          <FileIcon path={path} className="size-4 text-muted-foreground" />
          <span className="truncate">{fileName(path)}</span>
        </span>
      ) : (
        <span
          aria-current="page"
          title={fileName(path)}
          className="min-w-16 shrink truncate px-1 @2xs:px-1.5"
        >
          {fileName(path)}
        </span>
      )}
    </nav>
  )
}

interface Step {
  name: string
  path: string
  onOpen: () => void
}

/** Files can also be let go on the folders of the way, to take them out of the one on the screen. */
const TARGET = 'bg-primary/10 text-primary ring-2 ring-primary'

function Crumb({name, path, onOpen}: Step) {
  const workspace = useWorkspace()
  const {zone, isOver} = useFolderDrop(path, onOpen)
  return (
    <ContextMenu
      items={
        path === RESULTS ? (
          <MenuItem
            icon={<FolderOpen className="size-4" />}
            onSelect={() => app.revealFile(workspace.id, path)}
          >
            {copy.panel.reveal}
          </MenuItem>
        ) : (
          <FileMenuItems paths={[`${path}/`]} />
        )
      }
    >
      <button
        type="button"
        title={name}
        onClick={onOpen}
        className={`hidden h-7 min-w-8 shrink-3 truncate rounded-lg px-1.5 @2xs:block ${isOver ? TARGET : 'text-muted-foreground hover:bg-zinc-950/5 hover:text-foreground'}`}
        {...zone}
      >
        {name}
      </button>
    </ContextMenu>
  )
}

function ParentButton({name, path, onOpen}: Step) {
  const {zone, isOver} = useFolderDrop(path, onOpen)
  return (
    <IconButton
      label={name}
      className={`@2xs:hidden ${isOver ? TARGET : ''}`}
      onClick={onOpen}
      {...zone}
    >
      <ChevronLeft className="size-4" />
    </IconButton>
  )
}
