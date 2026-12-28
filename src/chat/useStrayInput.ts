import {type RefObject, useEffect} from 'react'
import type {MessageEditorHandle} from './MessageEditor.tsx'

/** Where the keyboard already has something to do. */
const BUSY = 'input,textarea,select,[contenteditable=true],button,a,[role=slider]'
const LAYERS = '[role=dialog],[role=alertdialog],[role=menu]'

/**
 * What is written or pasted when nothing has the keyboard goes to the message box, as in T3 Code.
 * It happens after a click on the conversation, for example to copy a part of it.
 */
export function useStrayInput(editor: RefObject<MessageEditorHandle | null>) {
  useEffect(() => {
    const isStray = (event: Event) =>
      !event.defaultPrevented &&
      !(event.target instanceof Element && event.target.closest(BUSY)) &&
      !document.querySelector(LAYERS)
    const type = (event: KeyboardEvent) => {
      const isText = [...event.key].length === 1 && event.key !== ' '
      const isShortcut = event.metaKey || event.ctrlKey || event.altKey
      // The key is written once the box has the keyboard.
      if (isText && !isShortcut && !event.isComposing && isStray(event)) editor.current?.focus()
    }
    const paste = (event: ClipboardEvent) => {
      if (!event.clipboardData || !isStray(event)) return
      event.preventDefault()
      editor.current?.focus()
      editor.current?.paste(event.clipboardData)
    }
    window.addEventListener('keydown', type)
    window.addEventListener('paste', paste)
    return () => {
      window.removeEventListener('keydown', type)
      window.removeEventListener('paste', paste)
    }
  }, [editor])
}
