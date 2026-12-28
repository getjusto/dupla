import {useEffect, useEffectEvent, useId} from 'react'
import {useDropZone, useHeldFiles} from '../lib/dropZones.ts'
import {isFolder} from '../lib/files.ts'
import {parentOf} from '../lib/references.ts'
import {isResult} from '../lib/results.ts'
import {useFileActions} from './fileActions.ts'

/** How long the person waits over a closed folder for it to open, as in Finder. */
const OPEN_MS = 700

/** Whether moving `path` there changes something: not to where it is, nor inside itself. */
function canMove(path: string, folder: string): boolean {
  return (
    isResult(path) &&
    parentOf(path) !== folder &&
    !`${folder}/`.startsWith(path.replace(/\/?$/, '/'))
  )
}

/** One the person sent is copied: its message still needs it. */
function canKeep(path: string): boolean {
  return !isResult(path) && !isFolder(path)
}

/**
 * Makes an element take files for `folder`: the ones of the assistant move there, and the ones of
 * the person are copied, also from outside. `onStay` runs when the person stays over it without letting them go.
 */
export function useFolderDrop(folder: string, onStay?: () => void) {
  const id = useId()
  const {keep, leave, move} = useFileActions()
  const held = useHeldFiles()
  const canTake = (path: string) => canMove(path, folder) || canKeep(path)
  const zone = useDropZone(id, {
    accepts: known => known.some(canTake),
    onDrop: ({known, attachables}) => {
      const moving = known.filter(path => canMove(path, folder))
      const keeping = known.filter(canKeep)
      if (attachables.length) leave(attachables, folder)
      if (moving.length) move(moving, folder)
      if (keeping.length) keep(keeping, folder)
    },
  })
  const isOver = held?.over === id
  const stay = useEffectEvent(() => onStay?.())
  useEffect(() => {
    if (!isOver) return
    const timer = setTimeout(() => stay(), OPEN_MS)
    return () => clearTimeout(timer)
  }, [isOver])
  const isUseful = held !== null && (!held.known.length || held.known.some(canTake))
  const isMove = Boolean(held?.known.some(path => canMove(path, folder)))
  return {zone, isOver, isUseful, isMove}
}
