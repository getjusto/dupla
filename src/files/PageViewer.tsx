import {Monitor, Scan, Smartphone} from 'lucide-react'
import {type ReactNode, useLayoutEffect, useRef, useState} from 'react'
import {Segmented} from '../components/Segmented.tsx'
import {copy} from '../copy.ts'
import {usesInternet} from './ownFiles.ts'
import {PageFrame} from './PageFrame.tsx'
import {usePage} from './usePage.ts'

type Screen = 'fill' | 'computer' | 'phone'

const SCREENS: {value: Screen; label: string; icon: ReactNode}[] = [
  {value: 'fill', label: copy.browser.sizes.fill, icon: <Scan className="size-3.5" />},
  {value: 'computer', label: copy.browser.sizes.computer, icon: <Monitor className="size-3.5" />},
  {value: 'phone', label: copy.browser.sizes.phone, icon: <Smartphone className="size-3.5" />},
]
const COMPUTER_WIDTH = 1280
const PHONE = {width: 393, height: 852}
const MARGIN = 20

/** A page the assistant wrote, as it looks on each screen. */
export function PageViewer({html, path}: {html: string; path: string}) {
  const page = usePage(html, path)
  const [screen, setScreen] = useState<Screen>('fill')
  const place = useRef<HTMLDivElement>(null)
  const [area, setArea] = useState({width: 0, height: 0})
  useLayoutEffect(() => {
    const element = place.current
    if (!element) return
    const measure = () => setArea({width: element.clientWidth, height: element.clientHeight})
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  const phoneScale = Math.min(
    1,
    (area.width - MARGIN * 2) / PHONE.width,
    (area.height - MARGIN * 2) / PHONE.height,
  )
  const computerScale = Math.min(1, area.width / COMPUTER_WIDTH)
  const size = {
    fill: {width: area.width, height: area.height, scale: 1},
    computer: {width: COMPUTER_WIDTH, height: area.height / computerScale, scale: computerScale},
    phone: {...PHONE, scale: phoneScale},
  }[screen]
  const isPhone = screen === 'phone'
  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      {usesInternet(html) ? (
        <p className="border-b border-border/70 px-4 py-2 text-xs text-muted-foreground">
          {copy.panel.htmlNote}
        </p>
      ) : null}
      <div
        ref={place}
        className={`flex min-h-0 flex-1 justify-center overflow-hidden ${isPhone ? 'items-center bg-canvas' : 'bg-white'}`}
      >
        {area.width ? (
          <div
            style={{width: size.width * size.scale, height: size.height * size.scale}}
            className={isPhone ? 'overflow-hidden rounded-2xl ring-6 ring-zinc-800' : ''}
          >
            <div
              style={{width: size.width, height: size.height, transform: `scale(${size.scale})`}}
              className="flex origin-top-left"
            >
              {page === null ? null : <PageFrame html={page} />}
            </div>
          </div>
        ) : null}
      </div>
      <Segmented
        label={copy.browser.size}
        options={SCREENS}
        value={screen}
        onChange={setScreen}
        className="absolute right-3 bottom-3 shadow-card ring-1 ring-zinc-950/10"
      />
    </div>
  )
}
