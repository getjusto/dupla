import {getCurrentWindow} from '@tauri-apps/api/window'
import {type ReactNode, useEffect, useState} from 'react'
import {copy} from '../copy.ts'

const BUTTON =
  'flex h-full w-11.5 items-center justify-center text-[10px] text-foreground transition-colors'

/**
 * The top of the window in Windows, in place of the bar of the system: it moves the window and has
 * its buttons. As there, they work over a dialog too.
 */
export function WindowBar({children}: {children: ReactNode}) {
  const isMaximized = useIsMaximized()
  return (
    <div
      data-window-bar
      data-tauri-drag-region
      className="pointer-events-auto relative z-45 flex h-10 shrink-0 items-center justify-between bg-canvas pl-2"
    >
      {children}
      {/* From the icons of Windows. They aren't reached with Tab there either. */}
      <div className="ml-auto flex h-full font-['Segoe_Fluent_Icons','Segoe_MDL2_Assets']">
        <button
          type="button"
          tabIndex={-1}
          aria-label={copy.window.minimize}
          onClick={() => getCurrentWindow().minimize()}
          className={`${BUTTON} hover:bg-zinc-950/6 active:bg-zinc-950/10`}
        >
          {'\uE921'}
        </button>
        <button
          type="button"
          tabIndex={-1}
          aria-label={isMaximized ? copy.window.restore : copy.window.maximize}
          onClick={() => getCurrentWindow().toggleMaximize()}
          className={`${BUTTON} hover:bg-zinc-950/6 active:bg-zinc-950/10`}
        >
          {isMaximized ? '\uE923' : '\uE922'}
        </button>
        <button
          type="button"
          tabIndex={-1}
          aria-label={copy.window.close}
          onClick={() => getCurrentWindow().close()}
          className={`${BUTTON} hover:bg-[#c42b1c] hover:text-white active:bg-[#c42b1c]/90`}
        >
          {'\uE8BB'}
        </button>
      </div>
    </div>
  )
}

/** Moving the window, or making it bigger, isn't a click outside a dialog, which closes it. */
export function ignoreWindowBar(event: Event) {
  const isInBar = event.target instanceof Element && event.target.closest('[data-window-bar]')
  if (isInBar) event.preventDefault()
}

function useIsMaximized(): boolean {
  const [isMaximized, setIsMaximized] = useState(false)
  useEffect(() => {
    const window = getCurrentWindow()
    const look = () => window.isMaximized().then(setIsMaximized)
    look()
    const listening = window.onResized(look)
    return () => {
      listening.then(stop => stop())
    }
  }, [])
  return isMaximized
}
