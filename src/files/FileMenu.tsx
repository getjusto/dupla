import {
  Copy,
  Download,
  ExternalLink,
  FolderOpen,
  MessageSquarePlus,
  PanelRight,
  PenLine,
  SaveAll,
  Share,
  Trash2,
  X,
} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useShownChat, useWorkspace} from '../lib/appState.ts'
import {fileName, isFolder} from '../lib/files.ts'
import {panel} from '../lib/panelStore.ts'
import {isResult} from '../lib/results.ts'
import {PrintItems} from '../menus/PrintItems.tsx'
import {fileDocument, isPrintable} from '../print/documents.tsx'
import {useFileActions} from './fileActions.ts'
import {formatOf} from './formats.ts'

const ICON = 'size-4'

/** All that can be done with a file, a folder or several. The same wherever they are shown. */
export function FileMenuItems({
  paths,
  isOpen = false,
  onTakeOut,
  onRename,
}: {
  paths: readonly string[]
  /** It is already on the screen. */
  isOpen?: boolean
  /** Takes it out of the message that is being written, which already names it. */
  onTakeOut?: (() => void) | undefined
  /** Lets write its name. Without it, here it can't be changed. */
  onRename?: ((path: string) => void) | undefined
}) {
  const {id} = useWorkspace()
  const chatId = useShownChat()
  const actions = useFileActions()
  const [first = ''] = paths
  const isOne = paths.length === 1
  const isFile = isOne && !isFolder(first)
  return (
    <>
      {onTakeOut ? (
        <MenuItem icon={<X className={ICON} />} onSelect={onTakeOut}>
          {copy.chat.takeOut}
        </MenuItem>
      ) : (
        <MenuItem
          icon={<MessageSquarePlus className={ICON} />}
          onSelect={() => actions.addToMessage(paths)}
        >
          {copy.panel.addToMessage}
        </MenuItem>
      )}
      {isFile && !isOpen ? (
        <MenuItem
          icon={<PanelRight className={ICON} />}
          onSelect={() => chatId && panel.openFile(chatId, first)}
        >
          {copy.panel.openInTab}
        </MenuItem>
      ) : null}
      {/* A page written by the assistant opens only here, without scripts. */}
      {isFile && formatOf(first) !== 'html' ? (
        <MenuItem
          icon={<ExternalLink className={ICON} />}
          onSelect={() => actions.openOutside(first)}
        >
          {copy.panel.openFile}
        </MenuItem>
      ) : null}
      <MenuSeparator />
      <MenuItem icon={<Download className={ICON} />} onSelect={() => actions.download(paths)}>
        {copy.files.download}
      </MenuItem>
      {isFile ? (
        <MenuItem icon={<SaveAll className={ICON} />} onSelect={() => app.saveCopy(id, first)}>
          {copy.panel.saveCopy}
        </MenuItem>
      ) : null}
      {isFile && isPrintable(first) ? (
        <PrintItems
          name={fileName(first).replace(/\.[^.]+$/, '')}
          make={() => fileDocument(id, first)}
          {...(isOpen && {keys: '⌘P'})}
        />
      ) : null}
      <MenuItem icon={<Copy className={ICON} />} onSelect={() => actions.copy(paths)}>
        {copy.files.copy}
      </MenuItem>
      <MenuItem icon={<Share className={ICON} />} onSelect={() => actions.share(paths)}>
        {copy.files.share}
      </MenuItem>
      {isOne ? (
        <MenuItem icon={<FolderOpen className={ICON} />} onSelect={() => app.revealFile(id, first)}>
          {copy.panel.reveal}
        </MenuItem>
      ) : null}
      {paths.every(isResult) ? <MenuSeparator /> : null}
      {isOne && onRename ? (
        <MenuItem
          icon={<PenLine className={ICON} />}
          // Once the menu is gone: writing needs the focus it still has.
          onSelect={() => setTimeout(() => onRename(first))}
        >
          {copy.common.rename}
        </MenuItem>
      ) : null}
      {/* What the person sent stays with the messages that name it. */}
      {paths.every(isResult) ? (
        <MenuItem
          icon={<Trash2 className={ICON} />}
          isDestructive
          onSelect={() => actions.remove(paths)}
        >
          {copy.files.remove}
        </MenuItem>
      ) : null}
    </>
  )
}
