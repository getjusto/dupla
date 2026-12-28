import {createContext, useContext, useEffect, useState, useSyncExternalStore} from 'react'
import {app} from '../lib/app.ts'

const OPEN_PREFERENCE = 'sidebarOpen'
const WIDTH_PREFERENCE = 'sidebarWidth'
export const SIDEBAR_WIDTHS = {min: 200, usual: 248, max: 400}

function clamp(width: number): number {
  return Math.round(Math.max(SIDEBAR_WIDTHS.min, Math.min(width, SIDEBAR_WIDTHS.max)))
}

/** In a smaller window the list goes over the chat, and only while it is used. */
const ROOMY_WINDOW = '(min-width: 980px)'

export interface SidebarLayout {
  /** It has a place of its own beside the chat. */
  isOpen: boolean
  /** It is over the chat. */
  isFloating: boolean
  toggle: () => void
  /** What was wanted from the list is done. */
  leave: () => void
  width: number
  resize: (width: number) => void
  /** Remembers the width for the next time. */
  keepWidth: (width: number) => void
}

export const SidebarLayoutContext = createContext<SidebarLayout | null>(null)

export function useSidebar(): SidebarLayout {
  const layout = useContext(SidebarLayoutContext)
  if (!layout) throw new Error('useSidebar needs SidebarLayoutContext')
  return layout
}

function useIsRoomy(): boolean {
  return useSyncExternalStore(
    listener => {
      const query = window.matchMedia(ROOMY_WINDOW)
      query.addEventListener('change', listener)
      return () => query.removeEventListener('change', listener)
    },
    () => window.matchMedia(ROOMY_WINDOW).matches,
  )
}

/** Whether the list of chats is on the screen, as the person left it. */
export function useSidebarLayout(): SidebarLayout {
  const isRoomy = useIsRoomy()
  const [isWanted, setIsWanted] = useState(true)
  const [isVisiting, setIsVisiting] = useState(false)
  const [width, setWidth] = useState(SIDEBAR_WIDTHS.usual)
  useEffect(() => {
    app.preference(OPEN_PREFERENCE).then(stored => setIsWanted(stored !== 'false'))
    app.preference(WIDTH_PREFERENCE).then(stored => {
      if (Number(stored)) setWidth(clamp(Number(stored)))
    })
  }, [])
  useEffect(() => {
    if (!isVisiting) return
    const leave = (event: KeyboardEvent) => event.key === 'Escape' && setIsVisiting(false)
    document.addEventListener('keydown', leave)
    return () => document.removeEventListener('keydown', leave)
  }, [isVisiting])

  return {
    isOpen: isRoomy && isWanted,
    isFloating: !isRoomy && isVisiting,
    toggle: () => {
      if (!isRoomy) {
        setIsVisiting(!isVisiting)
        return
      }
      setIsWanted(!isWanted)
      app.setPreference(OPEN_PREFERENCE, String(!isWanted))
    },
    leave: () => setIsVisiting(false),
    width,
    resize: width => setWidth(clamp(width)),
    keepWidth: width => app.setPreference(WIDTH_PREFERENCE, String(clamp(width))),
  }
}
