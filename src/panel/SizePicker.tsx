import {Monitor, Scan, Smartphone} from 'lucide-react'
import type {ReactNode} from 'react'
import {Segmented} from '../components/Segmented.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import type {BrowserTab, Viewport} from '../types/index.ts'

type Size = 'fill' | 'computer' | 'phone'

/** The phone of most people: what the assistant calls `phone`. */
const PHONE: Viewport = {mode: 'fixed', width: 393, height: 852}
const COMPUTER_WIDTH = 1280
/** Up to here a site shows what it has for phones. */
const MAX_PHONE_WIDTH = 480

const SIZES: {value: Size; label: string; icon: ReactNode}[] = [
  {value: 'fill', label: copy.browser.sizes.fill, icon: <Scan className="size-3.5" />},
  {value: 'computer', label: copy.browser.sizes.computer, icon: <Monitor className="size-3.5" />},
  {value: 'phone', label: copy.browser.sizes.phone, icon: <Smartphone className="size-3.5" />},
]

export function isPhoneSize(viewport: Viewport): boolean {
  return viewport.mode === 'fixed' && viewport.width <= MAX_PHONE_WIDTH
}

function sizeOf(viewport: Viewport): Size {
  if (viewport.mode === 'fill') return 'fill'
  return isPhoneSize(viewport) ? 'phone' : 'computer'
}

/** With the shape of the panel, so the page uses all of it. */
function computerIn(panel: Element | null): Viewport {
  const {clientWidth = 0, clientHeight = 0} = panel ?? {}
  const shape = clientWidth ? clientHeight / clientWidth : 0.625
  return {mode: 'fixed', width: COMPUTER_WIDTH, height: Math.round(COMPUTER_WIDTH * shape)}
}

/** On what screen the page thinks it is. */
export function SizePicker({tab}: {tab: BrowserTab}) {
  const current = sizeOf(tab.viewport)
  return (
    <Segmented
      label={copy.browser.size}
      className="hidden @sm:flex"
      options={SIZES}
      value={current}
      onChange={(size, control) =>
        app.resizeTab(
          tab.id,
          size === 'fill'
            ? {mode: 'fill'}
            : size === 'phone'
              ? PHONE
              : computerIn(control.closest('[role=tabpanel]')),
        )
      }
    />
  )
}
