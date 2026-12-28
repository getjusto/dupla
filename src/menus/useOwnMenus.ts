import {useEffect} from 'react'
import {onAppEvent} from '../lib/app.ts'
import {openMenuAt, watchSelection} from './place.ts'

/** The right button only opens the menus of the app: the ones of WebKit are for pages. */
export function useOwnMenus() {
  useEffect(() => {
    const answer = (event: MouseEvent) => {
      // Where there is no menu, nothing opens.
      if (event.defaultPrevented) return
      event.preventDefault()
      // The menu that was open kept the pointer for itself, and now it is gone.
      const isBehindMenu =
        event.target === document.documentElement || event.target === document.body
      if (event.isTrusted && isBehindMenu) {
        setTimeout(() => openMenuAt({x: event.clientX, y: event.clientY}))
      }
    }
    window.addEventListener('contextmenu', answer)
    const stopSelection = watchSelection()
    const stopEvents = onAppEvent(event => {
      // Over a frame, such as a page the assistant wrote. Only the app hears it.
      if (event.type === 'frameMenu') openMenuAt(event)
    })
    return () => {
      window.removeEventListener('contextmenu', answer)
      stopSelection()
      stopEvents()
    }
  }, [])
}
