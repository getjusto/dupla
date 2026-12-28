import {Hand, X} from 'lucide-react'
import {IconButton} from '../components/Button.tsx'
import {copy} from '../copy.ts'
import {forgetDragTip, useDragTip} from '../lib/dragTip.ts'

/** Files don't look like they can be dragged: it is said until the person does it once. */
export function DragTip() {
  if (!useDragTip()) return null
  return (
    <div className="flex shrink-0 items-center gap-2.5 border-t border-border/70 py-1.5 pr-2 pl-4 text-xs text-muted-foreground">
      <Hand aria-hidden="true" className="size-4 shrink-0" />
      <p className="min-w-0 flex-1 text-pretty">{copy.files.dragTip}</p>
      <IconButton label={copy.common.gotIt} onClick={forgetDragTip}>
        <X className="size-4" />
      </IconButton>
    </div>
  )
}
