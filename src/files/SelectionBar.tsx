import {Download, MessageSquarePlus, Trash2, X} from 'lucide-react'
import type {ComponentProps} from 'react'
import {Button, IconButton} from '../components/Button.tsx'
import {copy} from '../copy.ts'
import {useFileActions} from './fileActions.ts'

/** What can be done with everything the person chose, while there is something. */
export function SelectionBar({
  paths,
  onDone,
  ...props
}: {paths: string[]; onDone: () => void} & ComponentProps<'div'>) {
  const {addToMessage, download, remove} = useFileActions()
  const act = (action: (paths: string[]) => unknown) => () => {
    action(paths)
    onDone()
  }
  return (
    <div className="@container absolute inset-x-3 bottom-3 z-20 flex justify-center" {...props}>
      <div
        role="toolbar"
        aria-label={copy.files.chosen(paths.length)}
        className="animate-rise flex min-w-0 items-center gap-1 rounded-xl bg-card py-1.5 pr-1.5 pl-3.5 shadow-popup ring-1 ring-zinc-950/10"
      >
        <span className="mr-2 truncate text-sm tabular-nums">
          {copy.files.chosen(paths.length)}
        </span>
        <Button
          variant="primary"
          icon={<MessageSquarePlus className="size-4" />}
          onClick={act(addToMessage)}
          className="@max-xs:hidden"
        >
          {copy.panel.addToMessage}
        </Button>
        <IconButton
          label={copy.panel.addToMessage}
          onClick={act(addToMessage)}
          className="@xs:hidden"
        >
          <MessageSquarePlus className="size-4" />
        </IconButton>
        <IconButton label={copy.files.download} onClick={act(download)}>
          <Download className="size-4" />
        </IconButton>
        <IconButton label={copy.files.remove} onClick={act(remove)}>
          <Trash2 className="size-4" />
        </IconButton>
        <IconButton label={copy.files.chooseNone} keys="Esc" onClick={onDone}>
          <X className="size-4" />
        </IconButton>
      </div>
    </div>
  )
}
