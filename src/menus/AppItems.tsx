import {Files, PanelLeft, PanelRight, Search, Settings, SquarePen} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useApp, useWorkspace} from '../lib/appState.ts'
import {draftId, panel, usePanel} from '../lib/panelStore.ts'
import {useSidebar} from '../sidebar/sidebarLayout.ts'

const ICON = 'size-4'

/** What can be done from anywhere: the menu of the empty parts of the window. */
export function AppItems({
  onSearch,
  onOpenSettings,
}: {
  onSearch: () => void
  onOpenSettings: () => void
}) {
  const {chat, selectChat} = useApp()
  const workspace = useWorkspace()
  const sidebar = useSidebar()
  const panelId = chat?.id ?? draftId(workspace.id)
  const {isOpen} = usePanel(panelId)
  return (
    <>
      <MenuItem icon={<SquarePen className={ICON} />} keys="⌘N" onSelect={() => selectChat(null)}>
        {copy.sidebar.newChat}
      </MenuItem>
      <MenuItem icon={<Search className={ICON} />} keys="⌘K" onSelect={onSearch}>
        {copy.sidebar.search}
      </MenuItem>
      <MenuItem
        icon={<Files className={ICON} />}
        keys="⇧⌘A"
        onSelect={() => panel.openFiles(panelId)}
      >
        {copy.panel.seeFiles}
      </MenuItem>
      <MenuSeparator />
      <MenuItem icon={<PanelLeft className={ICON} />} keys="⌘B" onSelect={sidebar.toggle}>
        {sidebar.isOpen ? copy.sidebar.hide : copy.sidebar.show}
      </MenuItem>
      <MenuItem
        icon={<PanelRight className={ICON} />}
        keys="⌘J"
        onSelect={() => panel.setOpen(panelId, !isOpen)}
      >
        {isOpen ? copy.chat.hidePanel : copy.chat.showPanel}
      </MenuItem>
      <MenuSeparator />
      <MenuItem icon={<Settings className={ICON} />} keys="⌘," onSelect={onOpenSettings}>
        {copy.sidebar.settings}
      </MenuItem>
    </>
  )
}
