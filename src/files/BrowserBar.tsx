import {ArrowDownWideNarrow, Ellipsis, LayoutGrid, Rows3, Search, X} from 'lucide-react'
import {type ReactNode, useRef} from 'react'
import {IconButton} from '../components/Button.tsx'
import {Menu, MenuItem} from '../components/Menu.tsx'
import {Segmented} from '../components/Segmented.tsx'
import {copy} from '../copy.ts'
import {useFind} from '../lib/finding.ts'
import {ORDERS, type Order} from '../lib/results.ts'
import {FilePath} from './FilePath.tsx'
import type {Layout} from './FilePicture.tsx'
import {FolderItems} from './FolderItems.tsx'

const LAYOUTS: {value: Layout; label: string; icon: ReactNode}[] = [
  {value: 'grid', label: copy.panel.grid, icon: <LayoutGrid className="size-3.5" />},
  {value: 'list', label: copy.panel.list, icon: <Rows3 className="size-3.5" />},
]

/** Where the person is in the files, and how they see them. */
export function BrowserBar({
  chatId,
  folder,
  search,
  onSearch,
  onLeaveSearch,
  layout,
  onLayout,
  order,
  onOrder,
  onNewFolder,
  onAdd,
}: {
  chatId: string
  folder: string
  /** `null` while the person isn't searching. */
  search: string | null
  onSearch: (search: string | null) => void
  /** From the box to what was found, with the keyboard. */
  onLeaveSearch: () => void
  /** `null` when there is only space for one. */
  layout: Layout | null
  onLayout: (layout: Layout) => void
  order: Order
  onOrder: (order: Order) => void
  onNewFolder: () => void
  /** The person chooses files of the computer. */
  onAdd: () => void
}) {
  const box = useRef<HTMLInputElement>(null)
  useFind('panel', () => {
    if (search === null) onSearch('')
    else box.current?.select()
  })
  return (
    <div className="flex h-10 shrink-0 items-center gap-1 border-b border-border/70 pr-2 pl-3">
      {search === null ? (
        <FilePath chatId={chatId} path={folder} />
      ) : (
        <>
          <Search className="size-4 shrink-0 text-muted-foreground" />
          <input
            ref={box}
            // biome-ignore lint/a11y/noAutofocus: the person just asked to write here
            autoFocus
            type="text"
            name="search-files"
            aria-label={copy.panel.searchFiles}
            placeholder={copy.panel.searchFiles}
            value={search}
            onChange={event => onSearch(event.target.value)}
            onKeyDown={event => {
              if (event.key === 'Escape') onSearch(null)
              if (event.key !== 'ArrowDown' && event.key !== 'Enter') return
              event.preventDefault()
              onLeaveSearch()
            }}
            className="h-7 min-w-0 flex-1 bg-transparent px-1 text-sm outline-none select-text placeholder:text-muted-foreground"
          />
        </>
      )}
      {search === null ? (
        <IconButton label={copy.panel.searchFiles} keys="⌘F" onClick={() => onSearch('')}>
          <Search className="size-4" />
        </IconButton>
      ) : (
        <IconButton label={copy.common.close} onClick={() => onSearch(null)}>
          <X className="size-4" />
        </IconButton>
      )}
      <Menu
        align="end"
        trigger={
          <IconButton label={copy.files.order}>
            <ArrowDownWideNarrow className="size-4" />
          </IconButton>
        }
      >
        {ORDERS.map(known => (
          <MenuItem key={known} checked={known === order} onSelect={() => onOrder(known)}>
            {copy.files.orders[known]}
          </MenuItem>
        ))}
      </Menu>
      {layout ? (
        <Segmented
          label={copy.panel.layout}
          options={LAYOUTS}
          value={layout}
          onChange={onLayout}
          className="mx-1"
        />
      ) : null}
      <Menu
        align="end"
        // A new folder is waiting for its name.
        onCloseAutoFocus={event => event.preventDefault()}
        trigger={
          <IconButton label={copy.files.more}>
            <Ellipsis className="size-4" />
          </IconButton>
        }
      >
        <FolderItems folder={folder} onNewFolder={onNewFolder} onAdd={onAdd} />
      </Menu>
    </div>
  )
}
