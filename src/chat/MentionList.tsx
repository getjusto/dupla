import {useEffect, useId, useState} from 'react'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {Found} from '../components/Found.tsx'
import {copy} from '../copy.ts'
import {fileName, isFolder} from '../lib/files.ts'
import {folderNames} from '../lib/results.ts'
import {useResults} from '../lib/resultsStore.ts'
import {matches} from '../lib/search.ts'

const MAX_SHOWN = 7

export interface Mentions {
  paths: string[]
  position: number
  setPosition: (position: number) => void
  /** Answers whether the key was for the list. */
  press: (key: string) => boolean
}

/** The files that can be named after an `@`, by what is written after it. */
export function useMentions(
  search: string | null,
  {onChoose, onClose}: {onChoose: (path: string) => void; onClose: () => void},
): Mentions {
  const files = useResults()
  const [position, setPosition] = useState(0)
  // biome-ignore lint/correctness/useExhaustiveDependencies: other files start from the first
  useEffect(() => setPosition(0), [search])
  const paths =
    search === null
      ? []
      : (files ?? [])
          .map(({path}) => path)
          .filter(path => !isFolder(path) && matches(path, search))
          // The ones called like that before the ones in a folder called like that.
          .toSorted(
            (a, b) => Number(matches(fileName(b), search)) - Number(matches(fileName(a), search)),
          )
          .slice(0, MAX_SHOWN)
  const current = Math.min(position, paths.length - 1)
  return {
    paths,
    position: current,
    setPosition,
    press: key => {
      const path = paths[current]
      if (!path) return false
      if (key === 'ArrowDown') setPosition((current + 1) % paths.length)
      else if (key === 'ArrowUp') setPosition((current - 1 + paths.length) % paths.length)
      else if (key === 'Enter' || key === 'Tab') onChoose(path)
      else if (key === 'Escape') onClose()
      else return false
      return true
    },
  }
}

/** Over the message box, while the person writes the name of a file. */
export function MentionList({
  mentions: {paths, position, setPosition},
  search,
  onChoose,
}: {
  mentions: Mentions
  search: string
  onChoose: (path: string) => void
}) {
  const id = useId()
  if (!paths.length) return null
  return (
    <div className="animate-enter absolute inset-x-0 bottom-full z-20 mb-2 origin-bottom rounded-xl border border-zinc-950/10 bg-popover p-1 shadow-popup">
      <p id={id} className="px-2 pt-1 pb-1.5 text-xs text-muted-foreground">
        {copy.chat.nameFile}
      </p>
      <div role="listbox" aria-labelledby={id}>
        {paths.map((path, index) => (
          // The keys are handled by the message box, which keeps the focus.
          // biome-ignore lint/a11y/useKeyWithClickEvents: see above
          <div
            key={path}
            role="option"
            tabIndex={-1}
            aria-selected={index === position}
            onPointerMove={() => setPosition(index)}
            onPointerDown={event => event.preventDefault()}
            onClick={() => onChoose(path)}
            className="flex items-center gap-2.5 rounded-lg p-1.5 text-sm aria-selected:bg-accent"
          >
            <FileThumbnail path={path} size="small" />
            <span className="min-w-0 truncate">
              <Found text={fileName(path)} search={search} />
            </span>
            <span className="ml-auto min-w-0 shrink truncate pr-1 text-xs text-muted-foreground">
              {folderNames(path).join(' / ')}
            </span>
          </div>
        ))}
      </div>
    </div>
  )
}
