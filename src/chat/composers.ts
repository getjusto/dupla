/** Lets other parts of the window write in the message box of a chat. */
import {draftOf, keepDraft, saveDrafts} from '../lib/drafts.ts'
import {referenceTo} from '../lib/references.ts'

export interface ComposerHandle {
  /** Adds a line, and leaves the cursor after it. */
  addLine: (text: string) => void
  /** Another part of the window changed the draft of the chat. */
  showDraft: () => void
  /** Names files of the workspace where the cursor is. */
  addFiles: (paths: readonly string[]) => void
}

const composers = new Map<string, ComposerHandle>()

/** The message box of a chat, while it is on the screen. */
export function registerComposer(chatId: string, composer: ComposerHandle): () => void {
  composers.set(chatId, composer)
  return () => {
    if (composers.get(chatId) === composer) composers.delete(chatId)
  }
}

/** Whether there is where to write in this chat now. */
export function hasComposer(chatId: string): boolean {
  return composers.has(chatId)
}

export function addLine(chatId: string, text: string) {
  composers.get(chatId)?.addLine(text)
}

/** Also in a chat that isn't on the screen: it is there when the person returns. */
export function addFiles(chatId: string, paths: readonly string[]) {
  const composer = composers.get(chatId)
  const names = paths.map(referenceTo).join(' ')
  if (composer) composer.addFiles(paths)
  else keepDraft(chatId, `${draftOf(chatId)} ${names} `.trimStart())
}

/** A message that the assistant never read goes back to where it was written. */
export function returnMessage(chatId: string, text: string) {
  keepDraft(chatId, [draftOf(chatId).trimEnd(), text].filter(Boolean).join('\n'))
  // It isn't in the chat anymore, and the app may be about to end.
  saveDrafts()
  composers.get(chatId)?.showDraft()
}
