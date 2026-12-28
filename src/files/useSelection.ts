import {useRef, useState} from 'react'

const NOTHING: ReadonlySet<string> = new Set()

export interface Selection {
  /** In the order they are seen. */
  paths: string[]
  has: (path: string) => boolean
  /** Chooses one or leaves it out. `isRange` also takes the ones since the last. */
  toggle: (path: string, isRange: boolean) => void
  selectAll: () => void
  clear: () => void
}

/** The files the person has chosen, to do something with all of them. */
export function useSelection(shown: string[]): Selection {
  const [chosen, setChosen] = useState(NOTHING)
  const last = useRef<string | null>(null)
  // One that was moved or deleted isn't chosen anymore.
  const paths = shown.filter(path => chosen.has(path))
  return {
    paths,
    has: path => chosen.has(path),
    toggle: (path, isRange) => {
      const next = new Set(paths)
      const from = isRange && last.current ? shown.indexOf(last.current) : -1
      const to = shown.indexOf(path)
      if (from >= 0) {
        for (const other of shown.slice(Math.min(from, to), Math.max(from, to) + 1)) next.add(other)
      } else if (!next.delete(path)) {
        next.add(path)
      }
      last.current = path
      setChosen(next)
    },
    selectAll: () => setChosen(new Set(shown)),
    clear: () => setChosen(NOTHING),
  }
}
