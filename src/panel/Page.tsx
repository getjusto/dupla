import {useCallback, useEffect, useLayoutEffect, useRef, useState} from 'react'
import {app, type Bounds, onAppEvent} from '../lib/app.ts'
import {OpenMenu} from '../menus/ContextMenu.tsx'
import {PagePlaceItems} from '../menus/PagePlaceItems.tsx'
import type {BrowserTab, PagePlace, Viewport} from '../types/index.ts'
import {tellPagePlace, useIsBrowserCovered} from './coverBrowser.ts'
import {isPhoneSize} from './SizePicker.tsx'

/** Around a page seen as in a phone, so it looks like one. A computer only has an edge. */
const PHONE_FRAME = 6

/** Leaves the space for the native view and tells it where that space is. */
export function Page({tab, isAssistantHere}: {tab: BrowserTab; isAssistantHere: boolean}) {
  const place = useRef<HTMLDivElement>(null)
  const isCovered = useIsBrowserCovered()
  const {photo, clearPhoto} = usePhoto(tab.id, isCovered)
  const [area, setArea] = useState({width: 0, height: 0})
  /** Where the right button was used in the page. */
  const [pointed, setPointed] = useState<PagePlace | null>(null)
  const {id, viewport} = tab
  const isFixed = viewport.mode === 'fixed'

  // biome-ignore lint/correctness/useExhaustiveDependencies: a fixed size changes the space
  useLayoutEffect(() => {
    const element = place.current
    if (!element) return
    const put = () => {
      const bounds = boundsOf(element)
      setArea({width: bounds.width, height: bounds.height})
      tellPagePlace({left: bounds.x, right: bounds.x + bounds.width})
      return isCovered ? undefined : app.placeTab(id, bounds)
    }
    put()?.then(clearPhoto)
    const observer = new ResizeObserver(put)
    observer.observe(element)
    window.addEventListener('resize', put)
    return () => {
      observer.disconnect()
      window.removeEventListener('resize', put)
    }
  }, [id, isCovered, isFixed, clearPhoto])

  useEffect(
    () =>
      onAppEvent(event => {
        if (event.type === 'pageMenu' && event.tabId === id) setPointed(event.place)
      }),
    [id],
  )

  // Another tab, or none, goes in this place.
  useEffect(
    () => () => {
      tellPagePlace(null)
      app.hideBrowser()
    },
    [],
  )

  const screen = isFixed ? fit(area, viewport) : null
  const isPhone = isFixed && isPhoneSize(viewport)
  const frame = isPhone ? PHONE_FRAME : 0
  return (
    <div
      // The page never moves: only the color of what is around it changes.
      className={`flex min-h-0 flex-1 flex-col rounded-b-xl transition-shadow duration-200 ${isAssistantHere ? 'inset-ring-2 inset-ring-primary' : ''} ${isFixed ? (isPhone ? 'bg-canvas p-4' : 'bg-canvas p-2') : 'p-0.5 pt-0'}`}
    >
      <div ref={place} className="relative min-w-0 flex-1">
        {screen && area.width ? (
          <div
            aria-hidden="true"
            style={{
              left: (area.width - screen.width) / 2 - frame,
              top: -frame,
              width: screen.width + frame * 2,
              height: screen.height + frame * 2,
            }}
            className={`absolute shadow-card ${isPhone ? 'rounded-xl bg-zinc-800' : 'rounded-sm bg-card ring-1 ring-zinc-950/10'}`}
          />
        ) : null}
        {photo ? (
          <img
            src={photo}
            alt=""
            style={
              screen
                ? {
                    left: (area.width - screen.width) / 2,
                    width: screen.width,
                    height: screen.height,
                  }
                : {width: '100%', height: '100%'}
            }
            className="absolute top-0 object-cover object-top-left"
          />
        ) : null}
        {pointed ? (
          <OpenMenu
            key={`${pointed.x} ${pointed.y}`}
            place={pointed}
            onClose={() => setPointed(null)}
          >
            <PagePlaceItems tab={tab} place={pointed} />
          </OpenMenu>
        ) : null}
      </div>
    </div>
  )
}

/** Longer than this and what covers the page can't wait for its picture. */
const PHOTO_MS = 200

/**
 * The native view is always above the interface, so it has to go away when something covers it.
 * A picture of it stays in its place: nobody notices the change.
 */
function usePhoto(id: string, isCovered: boolean) {
  const [photo, setPhoto] = useState<string | null>(null)
  const clearPhoto = useCallback(() => {
    // The native view needs a moment to be drawn over it.
    setTimeout(() => setPhoto(null), 50)
  }, [])

  useEffect(() => {
    if (!isCovered) return
    let isCurrent = true
    const take = async () => {
      const bytes = await app.photographTab(id, Math.round(window.innerWidth * devicePixelRatio))
      const url = URL.createObjectURL(new Blob([bytes], {type: 'image/jpeg'}))
      const image = new Image()
      image.src = url
      await image.decode()
      if (isCurrent) setPhoto(url)
    }
    const late = new Promise(resolve => setTimeout(resolve, PHOTO_MS))
    Promise.race([take(), late])
      .catch(error => console.error('Could not photograph a page', error))
      .then(() => new Promise(requestAnimationFrame))
      .then(() => (isCurrent ? app.hideBrowser() : undefined))
    return () => {
      isCurrent = false
    }
  }, [id, isCovered])

  useEffect(() => () => URL.revokeObjectURL(photo ?? ''), [photo])
  return {photo, clearPhoto}
}

/** How the native view looks: the same size, or smaller if it doesn't fit. */
function fit(
  area: {width: number; height: number},
  {width, height}: Extract<Viewport, {mode: 'fixed'}>,
) {
  const scale = Math.min(area.width / width, area.height / height, 1)
  return {width: width * scale, height: height * scale}
}

function boundsOf(element: HTMLElement): Bounds {
  const {x, y, width, height} = element.getBoundingClientRect()
  return {x, y, width, height}
}
