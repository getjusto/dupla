import {Check, Download, MessageSquarePlus} from 'lucide-react'
import type {ComponentProps, ReactNode} from 'react'
import {IconButton} from '../components/Button.tsx'
import {Found} from '../components/Found.tsx'
import {copy} from '../copy.ts'
import {agoText} from '../lib/dates.ts'
import {useCarriedFiles, useFileDrag} from '../lib/fileDrag.ts'
import {fileName} from '../lib/files.ts'
import type {ResultFolder} from '../lib/results.ts'
import {hasShortcutKey} from '../lib/system.ts'
import {FolderPicture, type Layout} from './FilePicture.tsx'
import {useFileActions} from './fileActions.ts'
import {NameInput} from './NameInput.tsx'
import {FILE_ATTRIBUTE} from './useFileKeys.ts'
import {useFolderDrop} from './useFolderDrop.ts'
import type {Selection} from './useSelection.ts'

/** A file or a folder of the list. It can be dragged to the message, to Finder or anywhere. */
export function FileItem({
  layout,
  path,
  detail,
  modifiedAt,
  picture,
  search = '',
  isNew = false,
  isCurrent = false,
  isTarget = false,
  isRenaming = false,
  onRenamed,
  selection,
  onOpen,
  ...props
}: {
  layout: Layout
  /** Ends in `/` when it is a folder. */
  path: string
  detail: string
  modifiedAt: number
  /** What it looks like. */
  picture: ReactNode
  /** Stands out in its name. */
  search?: string
  /** The person hasn't seen it as it is now. */
  isNew?: boolean
  /** It is open beside the list. */
  isCurrent?: boolean
  /** What the person drags would go inside. */
  isTarget?: boolean
  /** The person is writing another name for it. */
  isRenaming?: boolean
  onRenamed: (path: string | null) => void
  selection: Selection
  onOpen: (isByKeyboard: boolean) => void
} & ComponentProps<'div'>) {
  const name = fileName(path)
  const isSelected = selection.has(path)
  const isSelecting = selection.paths.length > 0
  // Dragging one of the chosen ones takes all of them.
  const drag = useFileDrag(isSelected ? selection.paths : [path])
  const isCarried = useCarriedFiles().includes(path)
  const isGrid = layout === 'grid'
  const state = isTarget
    ? 'bg-primary/10 ring-2 ring-primary'
    : isCarried
      ? 'opacity-40'
      : isSelected
        ? 'bg-primary/8 ring-1 ring-primary/30'
        : isCurrent
          ? 'bg-canvas'
          : 'hover:bg-canvas/70 data-[state=open]:bg-canvas'
  if (isRenaming) {
    return (
      <div
        className={`flex rounded-xl bg-canvas ${isGrid ? 'flex-col gap-2 p-1.5' : 'items-center gap-3 p-2'}`}
      >
        {picture}
        <NameInput
          path={path}
          onClose={onRenamed}
          className={isGrid ? 'mx-0.5 py-0.5' : 'flex-1 py-1'}
        />
      </div>
    )
  }
  return (
    <div className={`group relative rounded-xl ${state}`} {...drag} {...props}>
      <button
        type="button"
        title={name}
        aria-current={isCurrent ? 'page' : undefined}
        {...{[FILE_ATTRIBUTE]: path}}
        onClick={event => {
          if (hasShortcutKey(event) || event.shiftKey || isSelecting)
            selection.toggle(path, event.shiftKey)
          // A click without a pointer comes from the keyboard.
          else onOpen(event.detail === 0)
        }}
        className={`flex w-full rounded-xl text-left text-sm ${isGrid ? 'flex-col gap-2 p-1.5' : 'items-center gap-3 p-2'}`}
      >
        {picture}
        <span className={`flex min-w-0 flex-col ${isGrid ? 'w-full px-1 pb-0.5' : 'flex-1'}`}>
          <span className={isGrid ? 'line-clamp-2 leading-snug wrap-anywhere' : 'truncate'}>
            {isNew ? (
              <span
                role="img"
                aria-label={copy.files.isNew}
                className="mr-1.5 inline-block size-2 rounded-full bg-primary"
              />
            ) : null}
            <Found text={name} search={search} />
          </span>
          <span className="truncate text-xs text-muted-foreground tabular-nums">{detail}</span>
        </span>
        {isGrid ? null : (
          <span className="shrink-0 text-xs text-muted-foreground tabular-nums group-focus-within:invisible group-hover:invisible">
            {agoText(modifiedAt)}
          </span>
        )}
      </button>
      <SelectionMark
        name={name}
        isSelected={isSelected}
        isShown={isSelecting}
        onToggle={isRange => selection.toggle(path, isRange)}
        className={isGrid ? 'top-3 left-3' : 'top-1/2 left-4 -translate-y-1/2'}
      />
      {isSelecting ? null : (
        <QuickActions
          path={path}
          className={
            isGrid
              ? 'top-3 right-3 rounded-lg bg-card/95 p-0.5 shadow-card ring-1 ring-zinc-950/5'
              : 'inset-y-0 right-2'
          }
        />
      )}
    </div>
  )
}

/** Chooses a file without opening it. */
function SelectionMark({
  name,
  isSelected,
  isShown,
  onToggle,
  className,
}: {
  name: string
  isSelected: boolean
  /** Also when the pointer isn't there. */
  isShown: boolean
  onToggle: (isRange: boolean) => void
  className: string
}) {
  return (
    <button
      type="button"
      // Tab goes from file to file: the keyboard has other ways to these (`useFileKeys.ts`).
      tabIndex={-1}
      aria-pressed={isSelected}
      aria-label={copy.files.choose(name)}
      title={copy.files.choose(name)}
      onClick={event => onToggle(event.shiftKey)}
      className={`absolute flex size-5 items-center justify-center rounded-full shadow-card before:absolute before:-inset-2 ${isSelected ? 'bg-primary text-white' : 'bg-card/95 text-transparent ring-1 ring-zinc-950/20 hover:text-zinc-400'} ${isShown || isSelected ? '' : 'pointer-events-none opacity-0 group-focus-within:pointer-events-auto group-focus-within:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100'} ${className}`}
    >
      <Check className="size-3" strokeWidth={3} />
    </button>
  )
}

/** What is done the most with a file, one click away. */
function QuickActions({path, className}: {path: string; className: string}) {
  const {addToMessage, download} = useFileActions()
  return (
    <div
      className={`pointer-events-none absolute flex items-center opacity-0 group-focus-within:pointer-events-auto group-focus-within:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100 ${className}`}
    >
      <IconButton
        tabIndex={-1}
        label={copy.panel.addToMessage}
        onClick={() => addToMessage([path])}
      >
        <MessageSquarePlus className="size-4" />
      </IconButton>
      <IconButton tabIndex={-1} label={copy.files.download} onClick={() => download([path])}>
        <Download className="size-4" />
      </IconButton>
    </div>
  )
}

/** A folder of the list. It also takes what is let go on it, and opens if the person waits. */
export function FolderItem({
  layout,
  folder: {path, count, modifiedAt, newest},
  onOpen,
  ...props
}: {
  layout: Layout
  folder: ResultFolder
  onOpen: (isByKeyboard: boolean) => void
} & Omit<ComponentProps<typeof FileItem>, 'path' | 'detail' | 'modifiedAt' | 'picture'>) {
  const {zone, isOver} = useFolderDrop(path, () => onOpen(false))
  return (
    <FileItem
      layout={layout}
      path={`${path}/`}
      picture={<FolderPicture layout={layout} newest={newest} />}
      detail={count ? copy.panel.fileCount(count) : copy.files.emptyFolder}
      modifiedAt={modifiedAt}
      isTarget={isOver}
      onOpen={onOpen}
      {...zone}
      {...props}
    />
  )
}
