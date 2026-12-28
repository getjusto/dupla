import {Document} from '@tiptap/extension-document'
import {Paragraph} from '@tiptap/extension-paragraph'
import {Text} from '@tiptap/extension-text'
import {UndoRedo} from '@tiptap/extensions'
import {splitBlock} from '@tiptap/pm/commands'
import {closeHistory} from '@tiptap/pm/history'
import {type EditorState, Selection, TextSelection} from '@tiptap/pm/state'
import {type Editor, EditorContent, type UseEditorOptions, useEditor} from '@tiptap/react'
import {type Ref, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState} from 'react'
import {useWorkspace} from '../lib/appState.ts'
import {type Attachable, attach, readClipboard} from '../lib/attachments.ts'
import {tellCopy} from '../lib/copies.ts'
import {deleteFile, FileNode, finishCopy, takeLifted} from './FileNode.tsx'
import {
  FILE,
  type FileAttributes,
  fileNode,
  toDocument,
  toSlice,
  toText,
} from './messageDocument.ts'

const EXTENSIONS = [Document, Paragraph, Text, UndoRedo, FileNode]

export interface MessageEditorHandle {
  focus: () => void
  setText: (text: string) => void
  /** These go where the cursor is. */
  addFiles: (paths: readonly string[]) => void
  /** Leaves the cursor in this point of the window, if it is over the text. */
  point: (x: number, y: number) => void
  attach: (attachables: Attachable[]) => void
  paste: (data: DataTransfer) => void
  /** Puts a file in the place of the `@` that is being written. */
  completeMention: (path: string) => void
  /** Starts to name a file. */
  startMention: () => void
  /** Takes a file out of all the text. */
  removeFile: (path: string) => void
  /** The text once every file is copied. `null` if one couldn't be. */
  finishedText: () => Promise<string | null>
}

/**
 * Where a message is written: text with files between the words, as in T3 Code. What it holds is
 * the Markdown of the message (`lib/references.ts`).
 */
export function MessageEditor({
  ref,
  initialText,
  placeholder,
  onChange,
  onSubmit,
  onKeyDown,
  onCopying,
  onMention,
  onAttached,
  onAttachFailed,
}: {
  ref: Ref<MessageEditorHandle>
  initialText: string
  placeholder: string
  onChange: (text: string) => void
  onSubmit: () => void
  /** Answers whether the key was for the box and not for the text. */
  onKeyDown: (event: KeyboardEvent) => boolean
  /** Whether there are files that aren't in the text yet. */
  onCopying: (isCopying: boolean) => void
  /** What is written after an `@`, to name a file. `null` when it isn't that. */
  onMention: (search: string | null) => void
  /** A file whose copy ended when this wasn't on the screen anymore. */
  onAttached: (path: string) => void
  onAttachFailed: (error: unknown) => void
}) {
  const workspace = useWorkspace()
  /** The copies that didn't end. Each one answers whether it worked. */
  const copies = useRef(new Set<Promise<boolean>>())
  const given = {
    placeholder,
    onChange,
    onSubmit,
    onKeyDown,
    onCopying,
    onMention,
    onAttached,
    onAttachFailed,
  }
  /** The editor is made once, and calls what was given to it last. */
  const latest = useRef(given)
  useLayoutEffect(() => {
    latest.current = given
  })
  const [options] = useState<UseEditorOptions>(() => ({
    extensions: EXTENSIONS,
    content: toDocument(initialText),
    shouldRerenderOnTransaction: false,
    onUpdate: ({editor}) => latest.current.onChange(toText(editor.state.doc)),
    onTransaction: ({editor}) => latest.current.onMention(mentionAt(editor.state)?.search ?? null),
    onBlur: () => latest.current.onMention(null),
    editorProps: {
      attributes: () => ({
        role: 'textbox',
        'aria-multiline': 'true',
        'aria-label': latest.current.placeholder,
        class: 'min-h-11 px-4 pt-3 whitespace-pre-wrap wrap-anywhere outline-none select-text',
      }),
      clipboardTextSerializer: ({content}) => toText(content),
      handleKeyDown: (view, event) => {
        // Enter also accepts an accent or a word being composed.
        if (event.isComposing || event.keyCode === 229) return false
        if (latest.current.onKeyDown(event)) return true
        if (event.key !== 'Enter') return false
        if (event.shiftKey) splitBlock(view.state, view.dispatch)
        else latest.current.onSubmit()
        return true
      },
    },
  }))
  const editor = useEditor(options)

  const attachAll = (attachables: Attachable[]) => {
    const waiting = attachables.map(attachable => ({
      attachable,
      copy: {id: `${Date.now()}-${Math.random()}`, name: attachable.name},
    }))
    insertFiles(
      editor,
      waiting.map(({copy}) => ({path: null, copy})),
    )
    latest.current.onCopying(true)
    // One after the other: a hundred at once would all be in memory.
    let previous: Promise<unknown> = Promise.resolve()
    for (const {attachable, copy} of waiting) {
      const copying = previous.then(async () => {
        const progress = (part: number) => tellCopy(copy.id, part)
        const path = await attach(workspace.id, attachable, {progress}).catch(error => {
          latest.current.onAttachFailed(error)
          return null
        })
        finishCopy(copy.id, path)
        // `FileNode` does the rest.
        if (!editor.isDestroyed) editor.view.dispatch(editor.state.tr)
        else if (path) latest.current.onAttached(path)
        return path !== null
      })
      copies.current.add(copying)
      copying.finally(() => {
        copies.current.delete(copying)
        if (!copies.current.size) latest.current.onCopying(false)
      })
      previous = copying
    }
  }

  const paste = (data: DataTransfer) => {
    const {files, text} = readClipboard(data)
    if (text) {
      const {state, view} = editor
      view.dispatch(state.tr.replaceSelection(toSlice(state.schema, text)).scrollIntoView())
    }
    if (files.length) attachAll(files)
  }

  useImperativeHandle(ref, () => ({
    focus: () => editor.view.focus(),
    setText: text => {
      if (toText(editor.state.doc) === text) return
      editor.commands.setContent(toDocument(text), {emitUpdate: true})
      editor.view.dispatch(editor.state.tr.setSelection(Selection.atEnd(editor.state.doc)))
    },
    addFiles: paths =>
      insertFiles(
        editor,
        paths.map(path => ({path, copy: null})),
        // One that was in this text moves: it isn't there twice.
        takeLifted(editor, paths[0]),
      ),
    point: (x, y) => {
      const {state, view} = editor
      const place = view.posAtCoords({left: x, top: y})
      if (!place || place.pos === state.selection.from) return
      // The cursor is only painted where the keyboard is.
      if (!view.hasFocus()) view.focus()
      const selection = Selection.near(state.doc.resolve(place.pos))
      view.dispatch(state.tr.setSelection(selection))
    },
    attach: attachAll,
    paste,
    completeMention: path => {
      const {state, view} = editor
      const mention = mentionAt(state)
      if (!mention) return
      const {from, to} = mention
      view.dispatch(state.tr.setSelection(TextSelection.create(state.doc, from, to)))
      insertFiles(editor, [{path, copy: null}])
      view.focus()
    },
    startMention: () => {
      const {$from} = editor.state.selection
      const before = $from.parent.textBetween(0, $from.parentOffset, null, '-').at(-1) ?? ' '
      editor.view.focus()
      editor.commands.insertContent(/\s/.test(before) ? '@' : ' @')
    },
    removeFile: path => {
      const {tr, doc} = editor.state
      doc.descendants((node, position) => {
        if (node.type.name === FILE && node.attrs.path === path) {
          deleteFile(tr, tr.mapping.map(position))
        }
      })
      editor.view.dispatch(tr)
    },
    finishedText: async () => {
      const results = await Promise.all(copies.current)
      // Without this box, what was written is the draft of its chat.
      return results.includes(false) || editor.isDestroyed ? null : toText(editor.state.doc)
    },
  }))

  // It takes the place of another one: the person goes on writing, unless they do it elsewhere.
  useEffect(() => {
    if (!document.activeElement?.matches('input,textarea')) editor.commands.focus('end')
  }, [editor])

  // biome-ignore lint/correctness/useExhaustiveDependencies: its name is read again
  useEffect(() => editor.view.dispatch(editor.state.tr), [editor, placeholder])

  return (
    <EditorContent
      editor={editor}
      onPasteCapture={event => {
        event.preventDefault()
        event.stopPropagation()
        paste(event.clipboardData)
      }}
    />
  )
}

/** After a space or at the beginning, as in an email address it means something else. */
const MENTION = /(?:^|\s)@([^\s@]{0,40})$/

/** The `@` before the cursor and what is written after it. */
function mentionAt({selection}: EditorState): {search: string; from: number; to: number} | null {
  const {$from, empty} = selection
  if (!empty) return null
  // A file takes one place, as a letter.
  const before = $from.parent.textBetween(0, $from.parentOffset, null, '\ufffc')
  const search = MENTION.exec(before)?.[1]
  if (search === undefined) return null
  return {search, from: $from.pos - search.length - 1, to: $from.pos}
}

/**
 * Puts files where the cursor is, apart from the words around them. `moved` is where one of them
 * was before.
 */
function insertFiles(editor: Editor, files: FileAttributes[], moved: number | null = null) {
  const {state, view} = editor
  const {$from, from, to} = state.selection
  const before = $from.parent.textBetween(0, $from.parentOffset, null, '-').at(-1) ?? ' '
  const space = {type: 'text', text: ' '}
  const content = files.flatMap(file => [fileNode(file), space])
  const nodes = [...(/\s/.test(before) ? [] : [space]), ...content].map(node =>
    state.schema.nodeFromJSON(node),
  )
  // Undoing takes out the files, and not what was written before them.
  const tr = closeHistory(state.tr).replaceWith(from, to, nodes)
  tr.setSelection(Selection.near(tr.doc.resolve(tr.mapping.map(to)), -1))
  if (moved !== null) deleteFile(tr, tr.mapping.map(moved))
  view.dispatch(tr.scrollIntoView())
}
