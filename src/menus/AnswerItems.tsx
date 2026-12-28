import {BookmarkPlus, Copy, MessageSquareReply, Save} from 'lucide-react'
import {addLine} from '../chat/composers.ts'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useFileActions} from '../files/fileActions.ts'
import {useApp, useShownChat, useWorkspace} from '../lib/appState.ts'
import {notify} from '../lib/notices.ts'
import {RESULTS, withFileNames} from '../lib/references.ts'
import {requests} from '../lib/requests.ts'
import {textDocument} from '../print/documents.tsx'
import {useAfterMenu} from './ContextMenu.tsx'
import {copyText} from './clipboard.ts'
import {PrintItems} from './PrintItems.tsx'

const ICON = 'size-4'

/** What can be done with something the assistant said. */
export function AnswerItems({text}: {text: string}) {
  const {chat} = useApp()
  const {id} = useWorkspace()
  const {leave} = useFileActions()
  return (
    <>
      <MenuItem icon={<Copy className={ICON} />} onSelect={() => copyText(text)}>
        {copy.menu.copyAnswer}
      </MenuItem>
      <MenuItem
        icon={<Save className={ICON} />}
        onSelect={() => {
          const name = `${copy.menu.answerName(chat?.title ?? '')}.md`
          leave([{name, file: new File([text], name, {type: 'text/markdown'})}], RESULTS)
        }}
      >
        {copy.menu.saveInFiles}
      </MenuItem>
      <PrintItems
        name={copy.menu.answerName(chat?.title ?? '')}
        make={() => textDocument(id, chat?.title ?? '', text, RESULTS)}
      />
    </>
  )
}

/** Keeps what the person wrote, to ask it again another day. */
export function SaveRequestItem({text}: {text: string}) {
  const {id} = useWorkspace()
  return (
    <MenuItem
      icon={<BookmarkPlus className={ICON} />}
      onSelect={async () => {
        await requests.add(id, text)
        notify({text: copy.requests.saved})
      }}
    >
      {copy.requests.save}
    </MenuItem>
  )
}

/** What can be done with something the person sent. */
export function MessageItems({text}: {text: string}) {
  const chatId = useShownChat()
  const after = useAfterMenu()
  return (
    <>
      <MenuItem icon={<Copy className={ICON} />} onSelect={() => copyText(withFileNames(text))}>
        {copy.menu.copyMessage}
      </MenuItem>
      <MenuItem
        icon={<MessageSquareReply className={ICON} />}
        onSelect={() => chatId && after(() => addLine(chatId, text))}
      >
        {copy.menu.reuseMessage}
      </MenuItem>
      <SaveRequestItem text={text} />
    </>
  )
}
