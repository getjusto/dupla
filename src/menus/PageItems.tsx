import {
  ArrowLeft,
  ArrowRight,
  Camera,
  CopyPlus,
  MessageSquarePlus,
  Printer,
  RotateCw,
} from 'lucide-react'
import {addFiles, addLine, hasComposer} from '../chat/composers.ts'
import {photograph} from '../chat/photograph.ts'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app, toAppError} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {attach} from '../lib/attachments.ts'
import {notify} from '../lib/notices.ts'
import {panel} from '../lib/panelStore.ts'
import type {BrowserTab} from '../types/index.ts'
import {useAfterMenu} from './ContextMenu.tsx'
import {AddressItems} from './LinkItems.tsx'

const ICON = 'size-4'

/** Leaves the beginning of a request in the message box, which has to be seen. */
export function askInMessage(chatId: string, request: string) {
  panel.setWide(chatId, false)
  addLine(chatId, request)
}

/** What can be done with a page of the browser, from its tab, its bar or itself. */
export function PageItems({
  tab,
  words = '',
}: {
  tab: BrowserTab
  /** What is written where the pointer is. */
  words?: string
}) {
  const {id: workspaceId} = useWorkspace()
  const after = useAfterMenu()
  const {id, chatId, url} = tab
  if (!url) return null
  const attachPhoto = async () => {
    try {
      addFiles(chatId, [await attach(workspaceId, await photograph(id, url))])
    } catch (error) {
      notify({text: copy.errors[toAppError(error).code], isError: true})
    }
  }
  return (
    <>
      {hasComposer(chatId) ? (
        <>
          <MenuItem
            icon={<MessageSquarePlus className={ICON} />}
            detail={words || undefined}
            onSelect={() =>
              after(() =>
                askInMessage(
                  chatId,
                  words ? copy.menu.changeHere(url, words) : copy.browser.changeRequest(url),
                ),
              )
            }
          >
            {words ? copy.menu.askHere : copy.browser.askForChange}
          </MenuItem>
          <MenuItem icon={<Camera className={ICON} />} onSelect={() => after(attachPhoto)}>
            {copy.chat.photographPage}
          </MenuItem>
          <MenuSeparator />
        </>
      ) : null}
      {tab.canGoBack ? (
        <MenuItem
          icon={<ArrowLeft className={ICON} />}
          keys="⌘["
          onSelect={() => app.moveTab(id, 'back')}
        >
          {copy.browser.back}
        </MenuItem>
      ) : null}
      {tab.canGoForward ? (
        <MenuItem
          icon={<ArrowRight className={ICON} />}
          keys="⌘]"
          onSelect={() => app.moveTab(id, 'forward')}
        >
          {copy.browser.forward}
        </MenuItem>
      ) : null}
      <MenuItem
        icon={<RotateCw className={ICON} />}
        keys="⌘R"
        onSelect={() => app.moveTab(id, 'reload')}
      >
        {copy.browser.reload}
      </MenuItem>
      <MenuItem icon={<CopyPlus className={ICON} />} onSelect={() => app.openTab(chatId, url)}>
        {copy.menu.duplicateTab}
      </MenuItem>
      <MenuItem icon={<Printer className={ICON} />} keys="⌘P" onSelect={() => app.printTab(id)}>
        {copy.print.print}
      </MenuItem>
      <MenuSeparator />
      <AddressItems url={url} />
    </>
  )
}
