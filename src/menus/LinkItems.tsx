import {ExternalLink, Globe, Link, MessageSquarePlus} from 'lucide-react'
import {addLine, hasComposer} from '../chat/composers.ts'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useShownChat} from '../lib/appState.ts'
import {panel} from '../lib/panelStore.ts'
import {useAfterMenu} from './ContextMenu.tsx'
import {copyText} from './clipboard.ts'

const ICON = 'size-4'

/** What can be done with the address of a page that isn't open here. */
export function LinkItems({url}: {url: string}) {
  const chatId = useShownChat()
  const after = useAfterMenu()
  return (
    <>
      {chatId ? (
        <MenuItem icon={<Globe className={ICON} />} onSelect={() => panel.openPage(chatId, url)}>
          {copy.menu.openLink}
        </MenuItem>
      ) : null}
      <AddressItems url={url} />
      {chatId && hasComposer(chatId) ? (
        <MenuItem
          icon={<MessageSquarePlus className={ICON} />}
          onSelect={() => after(() => addLine(chatId, `${url} `))}
        >
          {copy.panel.addToMessage}
        </MenuItem>
      ) : null}
    </>
  )
}

/** The same for the page that is on the screen. */
export function AddressItems({url}: {url: string}) {
  return (
    <>
      <MenuItem icon={<ExternalLink className={ICON} />} onSelect={() => app.openWeb(url)}>
        {copy.browser.openOutside}
      </MenuItem>
      <MenuItem icon={<Link className={ICON} />} onSelect={() => copyText(url)}>
        {copy.menu.copyLink}
      </MenuItem>
    </>
  )
}
