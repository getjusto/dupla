/** What was chosen in the menu of the app, or with its shortcuts (`src-tauri/src/menu.rs`). */
import {listen} from '@tauri-apps/api/event'
import {useEffect, useEffectEvent} from 'react'

export type MenuAction =
  | 'newChat'
  | 'search'
  | 'find'
  /** The same keys, in a page of the browser. */
  | 'findInPage'
  | 'settings'
  | 'checkUpdates'
  | 'toggleSidebar'
  | 'chooseModel'
  | 'togglePanel'
  | 'widenPanel'
  | 'files'
  | 'newTab'
  | 'closeTab'
  | 'print'
  | 'address'
  | 'reload'
  | 'back'
  | 'forward'
  | 'zoomIn'
  | 'zoomOut'
  | 'zoomReset'

const MENU_EVENT = 'menu-action'

export function onMenuAction(handler: (action: MenuAction) => void): () => void {
  const listening = listen<MenuAction>(MENU_EVENT, ({payload}) => handler(payload))
  return () => {
    listening.then(stop => stop())
  }
}

/** Does something each time an action of the menu is chosen, while the component is mounted. */
export function useMenuAction(action: MenuAction, run: () => void) {
  const choose = useEffectEvent(run)
  useEffect(() => onMenuAction(chosen => chosen === action && choose()), [action])
}
