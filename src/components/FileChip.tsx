import {Folder, X} from 'lucide-react'
import {HoverCard} from 'radix-ui'
import type {ReactNode} from 'react'
import {copy} from '../copy.ts'
import {FileMenuItems} from '../files/FileMenu.tsx'
import {kindOf} from '../files/formats.ts'
import {useCopyPart} from '../lib/copies.ts'
import {useCarriedFiles, useFileDrag} from '../lib/fileDrag.ts'
import {fileName, isFolder} from '../lib/files.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {FileIcon} from './FileIcon.tsx'
import {FileThumbnail} from './FileThumbnail.tsx'
import {Spinner} from './Spinner.tsx'

const MAX_NAME = 36
const SHOWN_END = 14
const LOOK =
  'inline-flex max-w-full items-baseline rounded-md bg-primary/8 font-medium text-primary'
const ICON = 'size-3.5 shrink-0'

/** The end of a name tells files apart: what is left out is the middle. */
function shortName(name: string): string {
  const characters = [...name]
  if (characters.length <= MAX_NAME) return name
  const start = characters.slice(0, MAX_NAME - SHOWN_END - 1).join('')
  return `${start}…${characters.slice(-SHOWN_END).join('')}`
}

function ChipName({children}: {children: string}) {
  return (
    // Without `truncate`: what hides its overflow has no baseline to share with the text.
    <span className="min-w-0 overflow-x-clip text-ellipsis whitespace-nowrap">
      {shortName(children)}
    </span>
  )
}

const percent = new Intl.NumberFormat('es', {style: 'percent', maximumFractionDigits: 0})

/** A file that is still being copied: there is only its name, and how much is left of a big one. */
export function ArrivingChip({id, name}: {id: string; name: string}) {
  const part = useCopyPart(id)
  return (
    <span
      role="img"
      aria-label={copy.chat.copying(name)}
      className={`${LOOK} relative gap-1 overflow-hidden px-1.5 leading-5`}
    >
      {part === null ? null : (
        <span
          style={{scale: `${part} 1`}}
          className="absolute inset-0 origin-left bg-primary/15 transition-[scale] duration-200"
        />
      )}
      <Spinner className={`${ICON} self-center`} />
      <ChipName>{name}</ChipName>
      {part === null ? null : (
        <span className="relative shrink-0 tabular-nums">{percent.format(part)}</span>
      )}
    </span>
  )
}

/**
 * A file inside a text. It opens beside the chat, shows what it is under the pointer, and can be
 * dragged to anywhere.
 */
export function FileChip({
  path,
  onOpen,
  onRemove,
  onLift,
}: {
  path: string
  onOpen: () => void
  /** Takes it out of the text, when the person can change it. */
  onRemove?: () => void
  /** It starts to be dragged. */
  onLift?: () => void
}) {
  const name = fileName(path)
  const {onDragStart, ...drag} = useFileDrag([path])
  const isCarried = useCarriedFiles().includes(path)
  const icon = isFolder(path) ? (
    <Folder aria-hidden="true" className={ICON} />
  ) : (
    <FileIcon path={path} className={ICON} />
  )
  return (
    <HoverCard.Root openDelay={350} closeDelay={80}>
      <ContextMenu items={<FileMenuItems paths={[path]} onTakeOut={onRemove} />}>
        <HoverCard.Trigger asChild>
          {/* biome-ignore lint/a11y/noStaticElementInteractions: the menu and the keys do the same */}
          <span
            data-chip
            {...drag}
            onDragStart={event => {
              onLift?.()
              onDragStart(event)
            }}
            className={`${LOOK} group/chip hover:bg-primary/14 ${isCarried ? 'opacity-40' : ''}`}
          >
            {onRemove ? (
              <button
                type="button"
                aria-label={copy.chat.removeAttachment(name)}
                title={copy.chat.takeOut}
                onClick={onRemove}
                className="flex self-stretch rounded-l-md pr-1 pl-1.5"
              >
                <span className="self-center group-hover/chip:hidden">{icon}</span>
                <X className={`${ICON} hidden self-center group-hover/chip:block`} />
              </button>
            ) : null}
            <button
              type="button"
              onClick={onOpen}
              className={`inline-flex min-w-0 items-baseline gap-1 rounded-md leading-5 [&_svg]:self-center ${onRemove ? 'pr-1.5' : 'px-1.5'}`}
            >
              {onRemove ? null : icon}
              <ChipName>{name}</ChipName>
            </button>
          </span>
        </HoverCard.Trigger>
      </ContextMenu>
      {isFolder(path) ? null : <Preview path={path} />}
    </HoverCard.Root>
  )
}

function Preview({path}: {path: string}): ReactNode {
  return (
    <HoverCard.Portal>
      <HoverCard.Content
        side="top"
        sideOffset={6}
        collisionPadding={12}
        className="animate-enter pointer-events-none z-50 w-56 origin-(--radix-hover-card-content-transform-origin) rounded-xl bg-popover p-1.5 text-sm shadow-popup ring-1 ring-zinc-950/10"
      >
        <span className="flex h-40 items-center justify-center overflow-hidden rounded-lg bg-canvas">
          <FileThumbnail path={path} size="tile" />
        </span>
        <span className="flex flex-col px-1.5 pt-1.5 pb-1">
          <span className="line-clamp-2 wrap-anywhere">{fileName(path)}</span>
          <span className="text-xs text-muted-foreground">{kindOf(path)}</span>
        </span>
      </HoverCard.Content>
    </HoverCard.Portal>
  )
}
