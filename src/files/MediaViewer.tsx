import {type ReactNode, useEffect, useState} from 'react'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {extensionOf, isVideo} from '../lib/files.ts'
import {useThumbnail} from '../lib/thumbnails.ts'
import {MIME_TYPES} from './formats.ts'

/** What goes in a call. */
const PART_BYTES = 8 * 1024 * 1024
/** All of it is in memory while it is seen. */
const MAX_BYTES = 600 * 1024 * 1024

const percent = new Intl.NumberFormat('es', {style: 'percent', maximumFractionDigits: 0})

function timeText(seconds: number): string {
  const rounded = Math.round(seconds)
  return `${Math.floor(rounded / 60)}:${String(rounded % 60).padStart(2, '0')}`
}

/** A video or a recording. A long one comes in parts, with what it looks like meanwhile. */
export function MediaViewer({
  path,
  size,
  modifiedAt,
  version,
  onMeasure,
  fallback,
}: {
  path: string
  size: number | undefined
  modifiedAt: number | undefined
  version: string | null
  onMeasure: (measure: string) => void
  /** For one that is too long. */
  fallback: ReactNode
}) {
  const {id} = useWorkspace()
  const [url, setUrl] = useState<string | null>(null)
  const [read, setRead] = useState(0)
  const [isLost, setIsLost] = useState(false)
  const picture = useThumbnail(path, modifiedAt)
  const isTooLong = size !== undefined && size > MAX_BYTES

  // biome-ignore lint/correctness/useExhaustiveDependencies: another change is another video
  useEffect(() => {
    if (isTooLong) return
    let isCurrent = true
    let made: string | null = null
    const load = async () => {
      const parts: ArrayBuffer[] = []
      for (let start = 0; isCurrent; start += PART_BYTES) {
        const part = await app.readPart(id, path, version, start, PART_BYTES)
        parts.push(part)
        if (part.byteLength < PART_BYTES) break
        setRead(start + part.byteLength)
      }
      if (!isCurrent) return
      made = URL.createObjectURL(new Blob(parts, {type: MIME_TYPES[extensionOf(path)] ?? ''}))
      setUrl(made)
    }
    load().catch(() => isCurrent && setIsLost(true))
    return () => {
      isCurrent = false
      if (made) URL.revokeObjectURL(made)
    }
  }, [id, path, version, modifiedAt, isTooLong])

  if (isTooLong || isLost) return fallback
  const measure = ({currentTarget: {duration}}: {currentTarget: HTMLMediaElement}) => {
    if (Number.isFinite(duration)) onMeasure(timeText(duration))
  }
  if (!isVideo(path)) {
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">
        {url ? (
          // biome-ignore lint/a11y/useMediaCaption: the files of the person don't have them
          <audio src={url} controls onLoadedMetadata={measure} className="w-full max-w-sm" />
        ) : null}
      </div>
    )
  }
  return (
    <div className="relative flex min-h-0 flex-1 items-center justify-center bg-canvas p-4">
      {url ? (
        // biome-ignore lint/a11y/useMediaCaption: the files of the person don't have them
        <video
          src={url}
          controls
          onLoadedMetadata={measure}
          onError={() => setIsLost(true)}
          className="max-h-full max-w-full rounded-lg shadow-card"
        />
      ) : (
        <>
          {picture ? (
            <img src={picture} alt="" className="size-full object-contain opacity-60" />
          ) : null}
          <p className="absolute flex items-center gap-2 rounded-full bg-zinc-900 px-3 py-1.5 text-sm text-white tabular-nums shadow-popup">
            <Spinner className="size-4 text-white" />
            {size && read ? copy.files.reading(percent.format(read / size)) : copy.files.opening}
          </p>
        </>
      )}
    </div>
  )
}
