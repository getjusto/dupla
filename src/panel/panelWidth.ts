import {useCallback, useEffect, useState} from 'react'
import {app} from '../lib/app.ts'

const WIDTH_PREFERENCE = 'panelWidth'
export const MIN_PANEL_WIDTH = 320
/** What the chat needs to stay readable, with the spaces around it. */
const CHAT_WIDTH = 376

export interface PanelWidth {
  width: number
  max: number
  resize: (width: number) => void
  keep: (width: number) => void
  reset: () => void
}

/** The width of the panel, as the person left it. `taken` is what the list of chats uses. */
export function usePanelWidth(taken: number): PanelWidth {
  const [windowWidth, setWindowWidth] = useState(() => window.innerWidth)
  const [wanted, setWanted] = useState<number | null>(null)
  useEffect(() => {
    app.preference(WIDTH_PREFERENCE).then(stored => {
      if (Number(stored)) setWanted(Number(stored))
    })
    const measure = () => setWindowWidth(window.innerWidth)
    window.addEventListener('resize', measure)
    return () => window.removeEventListener('resize', measure)
  }, [])
  const max = Math.max(MIN_PANEL_WIDTH, windowWidth - taken - CHAT_WIDTH)
  const width = Math.round(Math.max(MIN_PANEL_WIDTH, Math.min(wanted ?? windowWidth * 0.4, max)))
  const keep = useCallback((width: number) => {
    app.setPreference(WIDTH_PREFERENCE, String(Math.round(width)))
  }, [])
  const reset = useCallback(() => {
    setWanted(null)
    app.setPreference(WIDTH_PREFERENCE, '')
  }, [])
  return {width, max, resize: setWanted, keep, reset}
}
