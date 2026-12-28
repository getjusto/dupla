/**
 * The files of the workspace the person drags. The drag is the system's, so they can be let go in
 * Finder, in a mail or on a page. When it comes back to the interface it looks like any other
 * file: this knows it is one that already is in the workspace.
 */
import {type DragEvent, useSyncExternalStore} from 'react'
import {app} from './app.ts'
import {useWorkspace} from './appState.ts'
import {forgetDragTip} from './dragTip.ts'

/** Letting them go is told to the interface a moment before or after the drag ends. */
const LATE_DROP_MS = 800
const NONE: readonly string[] = []

let carried = NONE
const listeners = new Set<() => void>()

function carry(paths: readonly string[]) {
  carried = paths
  for (const listener of listeners) listener()
}

/** What the person has in their hand now. Folders end in `/`. */
export function carriedFiles(): readonly string[] {
  return carried
}

export function useCarriedFiles(): readonly string[] {
  return useSyncExternalStore(listener => {
    listeners.add(listener)
    return () => listeners.delete(listener)
  }, carriedFiles)
}

/** What makes something draggable. `paths` are the files it stands for. */
export function useFileDrag(paths: readonly string[]) {
  const {id} = useWorkspace()
  return {
    draggable: true,
    onDragStart: async (event: DragEvent) => {
      // The one of the web only works inside the window.
      event.preventDefault()
      event.stopPropagation()
      carry(paths)
      forgetDragTip()
      try {
        await app.dragFiles(id, [...paths])
      } finally {
        setTimeout(() => carried === paths && carry(NONE), LATE_DROP_MS)
      }
    },
  }
}
