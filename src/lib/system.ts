/** What changes between the systems where the app runs. */

export const isWindows = navigator.userAgent.includes('Windows')

/** What a bar leaves free at its left when it goes up to the corner of the window. In Windows, its
 * buttons and the one of the sidebar are in `WindowBar`. */
export const UNDER_WINDOW_BUTTONS = isWindows ? 'pl-2' : 'pl-20'

/** Whether the key of the shortcuts is down: ⌘ in a Mac, and Ctrl in Windows. */
export function hasShortcutKey(event: {metaKey: boolean; ctrlKey: boolean}): boolean {
  return isWindows ? event.ctrlKey : event.metaKey
}

/** The ones that aren't the same key with another name. */
const OWN_KEYS: Record<string, string> = {'⌘[': 'Alt+←', '⌘]': 'Alt+→'}
const NAMES: [string, string][] = [
  ['⌘', 'Ctrl'],
  ['⌥', 'Alt'],
  ['⇧', 'Mayús'],
  ['↩', 'Entrar'],
]

/** Keys written as in a Mac, `⇧⌘A`, as people read them in this system: `Ctrl+Mayús+A`. */
export function keysText(keys: string): string {
  if (!isWindows) return keys
  const own = OWN_KEYS[keys]
  if (own) return own
  const names = NAMES.filter(([sign]) => keys.includes(sign)).map(([, name]) => name)
  const rest = keys.replace(/[⌘⌥⇧↩]/g, '')
  return [...names, ...(rest ? [rest] : [])].join('+')
}
