import {ChevronRight, Globe} from 'lucide-react'
import {useContext} from 'react'
import {FileHandle} from '../components/FileHandle.tsx'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {kindOf} from '../files/formats.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {ViewItems} from '../menus/ViewItems.tsx'
import type {View} from '../types/index.ts'
import {ChatContext} from './chatContext.ts'

/** A page or a file the assistant showed, which open beside the chat. */
export function ViewCard({view}: {view: Extract<View, {kind: 'website' | 'file'}>}) {
  const {openPage, openFile} = useContext(ChatContext)
  const isFile = view.kind === 'file'
  const open = () => (isFile ? openFile(view.path) : openPage(view.url))
  const card = (
    <button
      type="button"
      onClick={open}
      className="flex w-full max-w-md items-center gap-3 self-start rounded-xl border border-border bg-card p-2.5 pr-3 text-left text-sm transition-[border-color,box-shadow] hover:border-zinc-950/20 hover:shadow-card"
    >
      {isFile ? (
        <FileThumbnail path={view.path} />
      ) : (
        <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-canvas text-muted-foreground">
          <Globe className="size-4" />
        </span>
      )}
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate font-medium">{view.title}</span>
        <span className="truncate text-xs text-muted-foreground">
          {isFile
            ? kindOf(view.path)
            : view.url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, '')}
        </span>
      </span>
      <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
    </button>
  )
  if (isFile) return <FileHandle path={view.path}>{card}</FileHandle>
  return (
    <ContextMenu isPart items={<ViewItems view={view} onOpen={open} />}>
      {card}
    </ContextMenu>
  )
}
