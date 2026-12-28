import {Files, Globe, LayoutDashboard, NotebookPen, Plug, Plus} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useShownChat, useWorkspace} from '../lib/appState.ts'
import {panel} from '../lib/panelStore.ts'
import type {SettingsSection} from '../settings/SettingsDialog.tsx'

const ICON = 'size-4'

/** What can be done with the project of the window. */
export function ProjectItems({
  onAdd,
  onOpenSettings,
}: {
  onAdd: () => void
  onOpenSettings: (section: SettingsSection) => void
}) {
  const {adminUrl, siteUrl} = useWorkspace()
  const chatId = useShownChat()
  return (
    <>
      {adminUrl && chatId ? (
        <MenuItem
          icon={<LayoutDashboard className={ICON} />}
          onSelect={() => panel.openPage(chatId, adminUrl)}
        >
          {copy.menu.openAdmin}
        </MenuItem>
      ) : null}
      {siteUrl && chatId ? (
        <MenuItem
          icon={<Globe className={ICON} />}
          onSelect={() => panel.openPage(chatId, siteUrl)}
        >
          {copy.menu.openSite}
        </MenuItem>
      ) : null}
      {chatId ? (
        <MenuItem icon={<Files className={ICON} />} onSelect={() => panel.openFiles(chatId)}>
          {copy.panel.seeFiles}
        </MenuItem>
      ) : null}
      <MenuSeparator />
      <MenuItem icon={<Plug className={ICON} />} onSelect={() => onOpenSettings('project')}>
        {copy.settings.sections.project}
      </MenuItem>
      <MenuItem
        icon={<NotebookPen className={ICON} />}
        onSelect={() => onOpenSettings('instructions')}
      >
        {copy.settings.sections.instructions}
      </MenuItem>
      <MenuSeparator />
      <MenuItem icon={<Plus className={ICON} />} onSelect={onAdd}>
        {copy.sidebar.add}
      </MenuItem>
    </>
  )
}
