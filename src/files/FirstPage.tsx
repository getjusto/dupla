import {useEffect, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {FileIcon} from '../components/FileIcon.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {useFileActions} from './fileActions.ts'

/** Points of its long side: enough to read a slide. */
const SIZE = 1400

/**
 * A file of another program: how its first page looks, as Finder shows it, and the way to open it
 * there.
 */
export function FirstPage({path, modifiedAt}: {path: string; modifiedAt: number | undefined}) {
  const {id} = useWorkspace()
  const {openOutside} = useFileActions()
  /** `undefined` while it is drawn, and `null` when nothing can draw it. */
  const [picture, setPicture] = useState<string | null | undefined>(undefined)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another change looks in another way
  useEffect(() => {
    let isCurrent = true
    let made: string | null = null
    app.thumbnail(id, path, SIZE).then(
      png => {
        if (!isCurrent) return
        made = URL.createObjectURL(new Blob([png], {type: 'image/png'}))
        setPicture(made)
      },
      () => isCurrent && setPicture(null),
    )
    return () => {
      isCurrent = false
      if (made) URL.revokeObjectURL(made)
    }
  }, [id, path, modifiedAt])

  if (picture === undefined) {
    return (
      <div className="flex flex-1 items-center justify-center text-zinc-400">
        <Spinner className="size-5" />
      </div>
    )
  }
  const button = <Button onClick={() => openOutside(path)}>{copy.panel.openFile}</Button>
  if (picture === null) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-4 px-8 pb-16 text-center">
        <FileIcon path={path} className="size-8 text-zinc-400" />
        <p className="text-sm text-muted-foreground">{copy.panel.cannotShow}</p>
        {button}
      </div>
    )
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col bg-canvas">
      <div className="flex min-h-0 flex-1 items-center justify-center p-6 pb-3">
        <img
          src={picture}
          alt=""
          className="max-h-full max-w-full rounded-md object-contain shadow-card"
        />
      </div>
      <div className="flex shrink-0 flex-wrap items-center justify-center gap-3 px-6 pb-4 text-sm text-muted-foreground">
        {copy.files.firstPage}
        {button}
      </div>
    </div>
  )
}
