/**
 * The pages of the browser are native views that always are above the interface. While a dialog is
 * open they have to be hidden, or they would cover the dialog.
 */
import {useEffect, useSyncExternalStore} from 'react'

let covers = 0
const listeners = new Set<() => void>()

function change(by: 1 | -1) {
  covers += by
  for (const listener of listeners) listener()
}

/** Hides the browser while the component is mounted, if it would be over it. */
export function useCoverBrowser(isOver = true) {
  useEffect(() => {
    if (!isOver) return
    change(1)
    return () => change(-1)
  }, [isOver])
}

/** Where the page on the screen is, from left to right. */
let shown: {left: number; right: number} | null = null
/** What a menu takes at the right of the pointer. */
const MENU_WIDTH = 330

export function tellPagePlace(place: {left: number; right: number} | null) {
  shown = place
}

/** Whether a menu that opens at `x` would have a part under the page. */
export function reachesPage(x: number): boolean {
  return shown !== null && x + MENU_WIDTH > shown.left && x < shown.right
}

export function useIsBrowserCovered(): boolean {
  return useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => covers > 0,
  )
}
