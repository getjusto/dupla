import {useEffect, useEffectEvent, useId} from 'react'
import {addFiles} from '../chat/composers.ts'
import {copy} from '../copy.ts'
import {toAppError} from '../lib/app.ts'
import {useApp, useWorkspace} from '../lib/appState.ts'
import {attach} from '../lib/attachments.ts'
import {useDropZone, useHeldFiles} from '../lib/dropZones.ts'
import {notify} from '../lib/notices.ts'
import type {Chat} from '../types/index.ts'

/** Waiting over a chat opens it, to let go in its message. */
const OPEN_MS = 700

/** Files let go on a chat of the list go to its message, and the chat opens. */
export function useChatDrop(chat: Chat) {
  const {selectChat} = useApp()
  const workspace = useWorkspace()
  const id = useId()
  const canTake = chat.agent !== 'claudeTerminal'
  const zone = useDropZone(id, {
    accepts: () => canTake,
    onDrop: async ({known, attachables}) => {
      if (!canTake) return
      if (attachables.length) notify({text: copy.files.copying(attachables.length), isBusy: true})
      try {
        const paths = [...known]
        for (const attachable of attachables) paths.push(await attach(workspace.id, attachable))
        addFiles(chat.id, paths)
        selectChat(chat.id)
        notify(null)
      } catch (error) {
        notify({text: copy.errors[toAppError(error).code], isError: true})
      }
    },
  })
  const isOver = useHeldFiles()?.over === id
  const open = useEffectEvent(() => selectChat(chat.id))
  useEffect(() => {
    if (!isOver || !canTake) return
    const timer = setTimeout(() => open(), OPEN_MS)
    return () => clearTimeout(timer)
  }, [isOver, canTake])
  return {zone, isOver: isOver && canTake}
}
