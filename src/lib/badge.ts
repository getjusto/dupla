import {getCurrentWindow} from '@tauri-apps/api/window'
import {useEffect} from 'react'

/** Counts on the icon of the app, in the Dock, the chats with something new for the person. */
export function useBadge(count: number) {
  useEffect(() => {
    getCurrentWindow()
      .setBadgeCount(count || undefined)
      .catch(error => console.error('Could not count on the icon', error))
  }, [count])
}
