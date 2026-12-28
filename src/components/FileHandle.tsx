import type {ComponentProps} from 'react'
import {FileMenuItems} from '../files/FileMenu.tsx'
import {useCarriedFiles, useFileDrag} from '../lib/fileDrag.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'

/** Around anything that stands for a file: it can be dragged anywhere, and has its menu. */
export function FileHandle({
  path,
  onTakeOut,
  className = '',
  ...props
}: {
  path: string
  /** Takes it out of the message that is being written. */
  onTakeOut?: () => void
} & ComponentProps<'div'>) {
  const drag = useFileDrag([path])
  const isCarried = useCarriedFiles().includes(path)
  return (
    <ContextMenu items={<FileMenuItems paths={[path]} onTakeOut={onTakeOut} />}>
      <div className={`${className} ${isCarried ? 'opacity-40' : ''}`} {...drag} {...props} />
    </ContextMenu>
  )
}
