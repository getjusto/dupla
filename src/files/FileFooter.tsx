import {ChevronLeft, ChevronRight} from 'lucide-react'
import {IconButton} from '../components/Button.tsx'
import {copy} from '../copy.ts'
import {agoText} from '../lib/dates.ts'
import type {WorkspaceFile} from '../types/index.ts'
import {kindOf, sizeText} from './formats.ts'

/** What an open file is, and the way to the others of its folder. */
export function FileFooter({
  file: {path, size, modifiedAt},
  measure,
  siblings,
  onOpen,
}: {
  file: WorkspaceFile
  /** What only its content says: the pixels of a picture, or the rows of a table. */
  measure: string | null
  /** The files of its folder, in the order of the list. */
  siblings: string[]
  onOpen: (path: string) => void
}) {
  const index = siblings.indexOf(path)
  const previous = siblings[index - 1]
  const next = siblings[index + 1]
  return (
    <div className="flex h-9 shrink-0 items-center gap-3 border-t border-border/70 pr-2 pl-4 text-xs text-muted-foreground tabular-nums">
      <p className="min-w-0 flex-1 truncate">
        {[kindOf(path), measure, sizeText(size), agoText(modifiedAt)].filter(Boolean).join(' · ')}
      </p>
      {siblings.length > 1 && index >= 0 ? (
        <div className="flex shrink-0 items-center gap-0.5">
          <IconButton
            label={copy.files.previous}
            keys="←"
            disabled={!previous}
            onClick={() => previous && onOpen(previous)}
          >
            <ChevronLeft className="size-4" />
          </IconButton>
          <span className="min-w-12 text-center">
            {copy.question.position(index + 1, siblings.length)}
          </span>
          <IconButton
            label={copy.files.next}
            keys="→"
            disabled={!next}
            onClick={() => next && onOpen(next)}
          >
            <ChevronRight className="size-4" />
          </IconButton>
        </div>
      ) : null}
    </div>
  )
}
