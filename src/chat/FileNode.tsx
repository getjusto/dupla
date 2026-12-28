import {type Editor, Node} from '@tiptap/core'
import type {Node as DocumentNode} from '@tiptap/pm/model'
import {type EditorState, Plugin, type Transaction} from '@tiptap/pm/state'
import {Decoration, DecorationSet} from '@tiptap/pm/view'
import {type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer} from '@tiptap/react'
import {useContext} from 'react'
import {ArrivingChip, FileChip} from '../components/FileChip.tsx'
import {ChatContext} from './chatContext.ts'
import {FILE, type FileAttributes} from './messageDocument.ts'

/** The copies that ended: where each file is, or `null` if it couldn't be copied. */
const finishedCopies = new Map<string, string | null>()

/** Tells it to every message box, also one where the person brings the file back later. */
export function finishCopy(id: string, path: string | null) {
  finishedCopies.set(id, path)
}

/** A file in the message box, as a chip between the words. */
export const FileNode = Node.create({
  name: FILE,
  group: 'inline',
  inline: true,
  atom: true,
  addAttributes: () => ({path: {default: null}, copy: {default: null}}),
  renderHTML: () => ['span'],
  addNodeView: () => ReactNodeViewRenderer(FileView, {as: 'span'}),
  addProseMirrorPlugins: () => [
    new Plugin({
      appendTransaction: (_transactions, _before, state) => settleCopies(state),
      props: {decorations: ({doc, selection}) => markSelected(doc, selection.from, selection.to)},
    }),
  ],
})

/** Takes out the file at `position`, with the space that separates it from what follows. */
export function deleteFile(tr: Transaction, position: number) {
  const next = tr.doc.resolve(position + 1).nodeAfter
  tr.delete(position, position + (next?.text?.startsWith(' ') ? 2 : 1))
}

/**
 * Gives the files their path once they are copied, and removes the ones that couldn't be. After
 * any change, because undo and redo can bring back one that was still waiting.
 */
function settleCopies(state: EditorState): Transaction | null {
  const {tr} = state
  // From the end, so the positions before it stay the same.
  const waiting: {position: number; path: string | null}[] = []
  state.doc.descendants((node, position) => {
    const {copy} = node.attrs as FileAttributes
    if (node.type.name === FILE && copy && finishedCopies.has(copy.id)) {
      waiting.unshift({position, path: finishedCopies.get(copy.id) ?? null})
    }
  })
  for (const {position, path} of waiting) {
    if (path) tr.setNodeMarkup(position, null, {path, copy: null})
    else deleteFile(tr, position)
  }
  return waiting.length ? tr.setMeta('addToHistory', false) : null
}

/** The browser doesn't paint the selection over something that isn't text. */
function markSelected(doc: DocumentNode, from: number, to: number): DecorationSet {
  const marks: Decoration[] = []
  if (from !== to) {
    doc.nodesBetween(from, to, (node, position) => {
      if (node.type.name === FILE) {
        marks.push(
          Decoration.node(position, position + 1, {class: '[&_[data-chip]]:bg-primary/25'}),
        )
      }
    })
  }
  return DecorationSet.create(doc, marks)
}

/** The chip of a message box that the person drags: let go in the text, it moves. */
let lifted: {editor: Editor; position: number; path: string} | null = null

/** Where the chip was, if `path` is the one that was lifted from this text. */
export function takeLifted(editor: Editor, path: string | undefined): number | null {
  const known = lifted
  lifted = null
  if (known?.editor !== editor || known.path !== path) return null
  const node = editor.state.doc.nodeAt(known.position)
  return node?.type.name === FILE && node.attrs.path === path ? known.position : null
}

function FileView({node, editor, getPos}: NodeViewProps) {
  const {openFile} = useContext(ChatContext)
  const {path, copy: pending} = node.attrs as FileAttributes
  return (
    <NodeViewWrapper as="span">
      {path ? (
        <FileChip
          path={path}
          onOpen={() => openFile(path)}
          onLift={() => {
            const position = getPos()
            lifted = position === undefined ? null : {editor, position, path}
          }}
          onRemove={() => {
            const position = getPos()
            if (position === undefined) return
            const {tr} = editor.state
            deleteFile(tr, position)
            editor.view.dispatch(tr)
            editor.view.focus()
          }}
        />
      ) : (
        <ArrivingChip id={pending?.id ?? ''} name={pending?.name ?? ''} />
      )}
    </NodeViewWrapper>
  )
}
