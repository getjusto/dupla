import {Copy, MessageSquarePlus, Search} from 'lucide-react'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useShownChat} from '../lib/appState.ts'
import {useAskAbout} from './askAbout.ts'
import {useAfterMenu} from './ContextMenu.tsx'

/** What can be done with a text that the person selected. */
export function SelectedTextItems({text}: {text: string}) {
  const ask = useAskAbout()
  const chatId = useShownChat()
  const after = useAfterMenu()
  return (
    <>
      {/* The one of the Mac, which also copies how it looks. */}
      <MenuItem
        icon={<Copy className="size-4" />}
        keys="⌘C"
        onSelect={() => after(() => app.edit('copy'))}
      >
        {copy.files.copy}
      </MenuItem>
      {ask ? (
        <MenuItem
          icon={<MessageSquarePlus className="size-4" />}
          onSelect={() => after(() => ask.run(text))}
        >
          {ask.label}
        </MenuItem>
      ) : null}
      {ask && chatId ? (
        <MenuItem
          icon={<Search className="size-4" />}
          onSelect={() => app.openTab(chatId, `? ${text}`)}
        >
          {copy.menu.searchWeb}
        </MenuItem>
      ) : null}
    </>
  )
}
