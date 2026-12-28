import {AtSign, Bookmark, Camera, Plus, Upload} from 'lucide-react'
import {IconButton} from '../components/Button.tsx'
import {Menu, MenuItem, Submenu} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {readAddress} from '../lib/addresses.ts'
import {useWorkspace} from '../lib/appState.ts'
import type {Attachable} from '../lib/attachments.ts'
import {usePanel} from '../lib/panelStore.ts'
import {requestTitle, useRequests} from '../lib/requests.ts'
import {useResults} from '../lib/resultsStore.ts'
import {useAfterMenu} from '../menus/ContextMenu.tsx'
import {photograph} from './photograph.ts'

interface AddActions {
  chatId: string
  /** From the computer. */
  onPick: () => void
  onMention: () => void
  onAttach: (attachables: Attachable[]) => void
  /** Writes one of the requests the person keeps. */
  onUse: (request: string) => void
  onError: (error: unknown) => void
}

/** Every way to add something to a message. */
export function AddMenu(actions: AddActions) {
  return (
    <Menu
      side="top"
      // What was chosen goes on in the message.
      onCloseAutoFocus={event => event.preventDefault()}
      trigger={
        <IconButton label={copy.chat.add} className="data-[state=open]:bg-zinc-950/6">
          <Plus className="size-4.5" />
        </IconButton>
      }
    >
      <AddItems {...actions} />
    </Menu>
  )
}

export function AddItems({chatId, onPick, onMention, onAttach, onUse, onError}: AddActions) {
  const requests = useRequests(useWorkspace().id)
  const after = useAfterMenu()
  const {pages, active, isOpen} = usePanel(chatId)
  const page = isOpen ? pages.find(({id, url}) => id === active && url) : undefined
  const hasFiles = Boolean(useResults()?.length)
  return (
    <>
      <MenuItem icon={<Upload className="size-4" />} onSelect={onPick}>
        {copy.chat.attach}
      </MenuItem>
      {hasFiles ? (
        <MenuItem
          icon={<AtSign className="size-4" />}
          keys="@"
          // Once the menu is gone: the message needs the focus it still has.
          onSelect={() => setTimeout(onMention)}
        >
          {copy.chat.nameFileAction}
        </MenuItem>
      ) : null}
      {page?.url ? (
        <MenuItem
          icon={<Camera className="size-4" />}
          detail={readAddress(page.url).host}
          onSelect={() =>
            page.url && photograph(page.id, page.url).then(photo => onAttach([photo]), onError)
          }
        >
          {copy.chat.photographPage}
        </MenuItem>
      ) : null}
      {requests.length ? (
        <Submenu icon={<Bookmark className="size-4" />} title={copy.requests.title}>
          {requests.map(({id, text}) => (
            <MenuItem key={id} onSelect={() => after(() => onUse(text))}>
              {requestTitle(text)}
            </MenuItem>
          ))}
        </Submenu>
      ) : null}
    </>
  )
}
