import {ChevronsLeftRight} from 'lucide-react'
import {useEffect, useState} from 'react'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {useObjectUrl} from '../lib/files.ts'

const LABEL =
  'pointer-events-none absolute top-2 rounded-md bg-zinc-950/60 px-1.5 py-0.5 text-xs text-white'

/** Two versions of a picture in the same place: the person moves the line between them. */
export function CompareViewer({
  path,
  modifiedAt,
  before,
  type,
}: {
  path: string
  /** When it got to how it is now. */
  modifiedAt: number | undefined
  before: ArrayBuffer
  type: string
}) {
  const workspace = useWorkspace()
  const [now, setNow] = useState<ArrayBuffer | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another change has other content
  useEffect(() => {
    let isCurrent = true
    app.readFile(workspace.id, path).then(
      content => isCurrent && setNow(content),
      error => console.error('Could not read a file to compare it', error),
    )
    return () => {
      isCurrent = false
    }
  }, [workspace.id, path, modifiedAt])
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center bg-canvas p-6">
      {now ? <Pair before={before} now={now} type={type} /> : null}
    </div>
  )
}

function Pair({before, now, type}: {before: ArrayBuffer; now: ArrayBuffer; type: string}) {
  const beforeUrl = useObjectUrl(before, type)
  const nowUrl = useObjectUrl(now, type)
  /** Where the line is, from 0 to 100. */
  const [line, setLine] = useState(50)
  if (!beforeUrl || !nowUrl) return null
  return (
    <div className="relative flex max-h-full max-w-full overflow-hidden rounded-md shadow-card has-focus-visible:outline-2 has-focus-visible:outline-primary">
      <img src={nowUrl} alt="" className="max-h-full max-w-full bg-canvas object-contain" />
      <img
        src={beforeUrl}
        alt=""
        style={{clipPath: `inset(0 ${100 - line}% 0 0)`}}
        className="absolute inset-0 size-full bg-canvas object-contain"
      />
      <span className={`${LABEL} left-2`}>{copy.panel.before}</span>
      <span className={`${LABEL} right-2`}>{copy.versions.now}</span>
      <div
        style={{left: `${line}%`}}
        className="pointer-events-none absolute inset-y-0 w-0.5 -translate-x-1/2 bg-white shadow-[0_0_0_1px] shadow-zinc-950/20"
      >
        <span className="absolute top-1/2 left-1/2 flex size-8 -translate-1/2 items-center justify-center rounded-full bg-white text-zinc-700 shadow-popup ring-1 ring-zinc-950/10">
          <ChevronsLeftRight className="size-4" />
        </span>
      </div>
      <input
        type="range"
        aria-label={copy.versions.line}
        min={0}
        max={100}
        step={0.5}
        value={line}
        onChange={event => setLine(Number(event.target.value))}
        className="absolute inset-0 size-full cursor-ew-resize appearance-none opacity-0"
      />
    </div>
  )
}
