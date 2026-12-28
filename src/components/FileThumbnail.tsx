import {Play} from 'lucide-react'
import {type RefObject, useEffect, useRef, useState} from 'react'
import {formatOf} from '../files/formats.ts'
import {usePage} from '../files/usePage.ts'
import {extensionOf, isVideo, useImageUrl, useTextFile} from '../lib/files.ts'
import {useThumbnail} from '../lib/thumbnails.ts'
import {FileIcon} from './FileIcon.tsx'

type Size = 'small' | 'row' | 'tile' | 'paper'

const PLACES: Record<Size, string> = {
  small: 'size-8 shrink-0 overflow-hidden rounded-lg bg-canvas ring-1 ring-zinc-950/5',
  row: 'size-9 shrink-0 overflow-hidden rounded-lg bg-canvas ring-1 ring-zinc-950/5',
  tile: 'size-full p-[8%]',
  paper: 'size-full',
}

/** Before it is on the screen, so the person doesn't see it arrive. */
const NEAR = '300px'

/** Whether an element is, or was, near what the person sees. */
function useIsNear(place: RefObject<Element | null>): boolean {
  const [isNear, setIsNear] = useState(false)
  useEffect(() => {
    const element = place.current
    if (!element || isNear) return
    const observer = new IntersectionObserver(
      ([entry]) => entry?.isIntersecting && setIsNear(true),
      {rootMargin: NEAR},
    )
    observer.observe(element)
    return () => observer.disconnect()
  }, [place, isNear])
  return isNear
}

/** What a file looks like, or what kind of file it is. */
export function FileThumbnail({
  path,
  version,
  size = 'row',
}: {
  path: string
  /** When it changed: it is drawn again. */
  version?: number
  /**
   * In a line it is a small square. In a tile all of it is seen, with its own shape. A paper
   * fills what is around it.
   */
  size?: Size
}) {
  const place = useRef<HTMLSpanElement>(null)
  const isNear = useIsNear(place)
  const drawn = useThumbnail(path, version, isNear)
  // As a picture of the interface, it can't ask for anything.
  const own = useImageUrl(isNear && extensionOf(path) === 'svg' ? path : null, version)
  const address = own ?? drawn
  const [isBroken, setIsBroken] = useState(false)
  const isTile = size === 'tile'
  // The letters of a page are only seen when it is big enough.
  const isOnlyText = !isTile && ['text', 'markdown'].includes(formatOf(path))
  if ((isTile || size === 'paper') && formatOf(path) === 'html') {
    return (
      <span ref={place} className="flex size-full">
        {isNear ? <PagePicture path={path} version={version} isTile={isTile} /> : null}
      </span>
    )
  }
  return (
    <span
      ref={place}
      className={`relative flex items-center justify-center text-muted-foreground ${PLACES[size]}`}
    >
      {address && !isBroken && !isOnlyText ? (
        <img
          src={address}
          alt=""
          draggable={false}
          onError={() => setIsBroken(true)}
          className={
            isTile
              ? 'max-h-full max-w-full rounded-sm object-contain shadow-card'
              : 'size-full object-cover object-top'
          }
        />
      ) : address === undefined && !isOnlyText ? null : (
        <FileIcon path={path} className={isTile ? 'size-7' : 'size-4'} />
      )}
      {isTile && address && isVideo(path) ? (
        <span className="absolute flex size-8 items-center justify-center rounded-full bg-zinc-950/60 text-white">
          <Play aria-hidden="true" className="ml-0.5 size-3.5 fill-current" />
        </span>
      ) : null}
    </span>
  )
}

/** A page is drawn here, small and as closed as when it is open: the system would load all of it. */
function PagePicture({
  path,
  version,
  isTile,
}: {
  path: string
  version: number | undefined
  isTile: boolean
}) {
  const text = usePage(useTextFile(path, version), path)
  return (
    <span
      className={`flex items-center justify-center text-muted-foreground ${isTile ? PLACES.tile : PLACES.paper}`}
    >
      {text === null ? null : (
        <span className="relative block h-full w-4/5 overflow-hidden rounded-sm bg-white shadow-card">
          <iframe
            title={path}
            aria-hidden="true"
            tabIndex={-1}
            sandbox=""
            scrolling="no"
            srcDoc={text}
            className="pointer-events-none absolute top-0 left-0 h-[500%] w-[500%] origin-top-left scale-20 border-0"
          />
        </span>
      )}
    </span>
  )
}
