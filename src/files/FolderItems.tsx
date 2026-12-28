import {
  ArrowDownWideNarrow,
  FolderOpen,
  FolderPlus,
  LayoutGrid,
  Rows3,
  TextSelect,
  Upload,
} from 'lucide-react'
import {MenuItem, MenuSeparator, Submenu} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {ORDERS, type Order} from '../lib/results.ts'
import type {Layout} from './FilePicture.tsx'

const ICON = 'size-4'

/** What can be put in a folder of the files, and the way to see it in Finder. */
export function FolderItems({
  folder,
  onNewFolder,
  onAdd,
}: {
  folder: string
  onNewFolder: () => void
  /** The person chooses files of the computer. */
  onAdd: () => void
}) {
  const workspace = useWorkspace()
  return (
    <>
      <MenuItem icon={<FolderPlus className={ICON} />} onSelect={onNewFolder}>
        {copy.files.newFolder}
      </MenuItem>
      <MenuItem icon={<Upload className={ICON} />} onSelect={onAdd}>
        {copy.files.add}
      </MenuItem>
      <MenuSeparator />
      <MenuItem
        icon={<FolderOpen className={ICON} />}
        onSelect={() => app.revealFile(workspace.id, folder)}
      >
        {copy.panel.reveal}
      </MenuItem>
    </>
  )
}

/** How the files of a folder are seen, for the menu of its empty space. */
export function FolderLookItems({
  layout,
  onLayout,
  order,
  onOrder,
  onSelectAll,
}: {
  /** `null` when there is only space for one. */
  layout: Layout | null
  onLayout: (layout: Layout) => void
  order: Order
  onOrder: (order: Order) => void
  onSelectAll: () => void
}) {
  return (
    <>
      <MenuItem icon={<TextSelect className={ICON} />} keys="⌘A" onSelect={onSelectAll}>
        {copy.menu.selectAll}
      </MenuItem>
      <Submenu icon={<ArrowDownWideNarrow className={ICON} />} title={copy.files.order}>
        {ORDERS.map(known => (
          <MenuItem key={known} checked={known === order} onSelect={() => onOrder(known)}>
            {copy.files.orders[known]}
          </MenuItem>
        ))}
      </Submenu>
      {layout ? (
        <MenuItem
          icon={layout === 'grid' ? <Rows3 className={ICON} /> : <LayoutGrid className={ICON} />}
          onSelect={() => onLayout(layout === 'grid' ? 'list' : 'grid')}
        >
          {layout === 'grid' ? copy.panel.list : copy.panel.grid}
        </MenuItem>
      ) : null}
    </>
  )
}
