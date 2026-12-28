import {Files, Maximize2, Minimize2, PanelRight, Plus, X} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {panel, tabIds, usePanel} from '../lib/panelStore.ts'

const ICON = 'size-4'

/** What can be done with the panel at the right of a chat. */
export function PanelItems({chatId}: {chatId: string}) {
  const state = usePanel(chatId)
  const ids = tabIds(state)
  return (
    <>
      <MenuItem
        icon={<Plus className={ICON} />}
        keys="⌘T"
        onSelect={() => panel.select(chatId, null)}
      >
        {copy.panel.open}
      </MenuItem>
      <MenuItem
        icon={<Files className={ICON} />}
        keys="⇧⌘A"
        onSelect={() => panel.openFiles(chatId)}
      >
        {copy.panel.seeFiles}
      </MenuItem>
      <MenuSeparator />
      <MenuItem
        icon={state.isWide ? <Minimize2 className={ICON} /> : <Maximize2 className={ICON} />}
        keys="⇧⌘J"
        onSelect={() => panel.setWide(chatId, !state.isWide)}
      >
        {state.isWide ? copy.panel.narrow : copy.panel.widen}
      </MenuItem>
      <MenuItem
        icon={<PanelRight className={ICON} />}
        keys="⌘J"
        onSelect={() => panel.setOpen(chatId, false)}
      >
        {copy.menu.hidePanel}
      </MenuItem>
      {ids.length ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={<X className={ICON} />}
            onSelect={() => {
              for (const id of ids) panel.close(chatId, id)
            }}
          >
            {copy.menu.closeAll}
          </MenuItem>
        </>
      ) : null}
    </>
  )
}

/** The end of the menu of each tab. */
export function CloseTabItems({chatId, id}: {chatId: string; id: string}) {
  const state = usePanel(chatId)
  const others = tabIds(state).filter(other => other !== id)
  return (
    <>
      <MenuItem
        icon={<X className={ICON} />}
        keys={state.active === id ? '⌘W' : undefined}
        onSelect={() => panel.close(chatId, id)}
      >
        {copy.common.close}
      </MenuItem>
      {others.length ? (
        <MenuItem
          icon={<X className={ICON} />}
          onSelect={() => {
            // First, so closing the one on the screen doesn't show another that is closing too.
            panel.select(chatId, id)
            for (const other of others) panel.close(chatId, other)
          }}
        >
          {copy.menu.closeOthers}
        </MenuItem>
      ) : null}
    </>
  )
}
