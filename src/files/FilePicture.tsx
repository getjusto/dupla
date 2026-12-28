import {Folder} from 'lucide-react'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import type {WorkspaceFile} from '../types/index.ts'

export type Layout = 'grid' | 'list'

/** The shape of every picture of the grid, so its rows line up. */
const TILE =
  'flex aspect-4/3 w-full items-center justify-center overflow-hidden rounded-lg bg-canvas ring-1 ring-zinc-950/5'

export function FilePicture({
  layout,
  path,
  version,
}: {
  layout: Layout
  path: string
  version: number
}) {
  if (layout === 'list') return <FileThumbnail path={path} version={version} />
  return (
    <span className={TILE}>
      <FileThumbnail path={path} version={version} size="tile" />
    </span>
  )
}

/** How the papers of a folder lie. */
const PAPERS = ['left-[9%] -rotate-6', 'left-[31%] -translate-y-1', 'left-[53%] rotate-6']

/** A folder, with its last files coming out of it. */
export function FolderPicture({layout, newest}: {layout: Layout; newest: WorkspaceFile[]}) {
  if (layout === 'list') {
    return (
      <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/8 text-primary">
        <Folder aria-hidden="true" className="size-4 fill-primary/15" />
      </span>
    )
  }
  return (
    <span className="relative block aspect-4/3 w-full overflow-hidden rounded-lg bg-primary/6 ring-1 ring-primary/8">
      {newest.map(({path, modifiedAt}, index) => (
        <span
          key={path}
          className={`absolute top-[14%] flex h-[70%] w-[38%] items-center justify-center overflow-hidden rounded-sm bg-card shadow-card ring-1 ring-zinc-950/5 transition-[translate] duration-200 ease-out group-hover:-translate-y-1.5 motion-reduce:transition-none ${PAPERS[index]}`}
        >
          <FileThumbnail path={path} version={modifiedAt} size="paper" />
        </span>
      ))}
      <span className="absolute inset-x-0 bottom-0 h-[46%] rounded-t-md border-t border-white/60 bg-[color-mix(in_oklab,var(--color-primary)_18%,white)]" />
    </span>
  )
}
