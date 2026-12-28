/** The document of the message box: a paragraph for each line, with its files between the words. */
import type {JSONContent} from '@tiptap/core'
import {type Fragment, type Node, type Schema, Slice} from '@tiptap/pm/model'
import {messageParts, referenceTo} from '../lib/references.ts'

/** Name of the node of a file. */
export const FILE = 'file'

export interface FileAttributes {
  /** `null` until it is copied to the workspace. */
  path: string | null
  /** The copy it waits for, and the name it had. */
  copy: {id: string; name: string} | null
}

export function fileNode(attributes: FileAttributes): JSONContent {
  return {type: FILE, attrs: attributes}
}

export function toDocument(text: string): JSONContent {
  return {
    type: 'doc',
    content: text.split('\n').map(line => ({
      type: 'paragraph',
      content: messageParts(line).map(part =>
        typeof part === 'string'
          ? {type: 'text', text: part}
          : fileNode({path: part.path, copy: null}),
      ),
    })),
  }
}

/** Some text of a message to put in the middle of another one. */
export function toSlice(schema: Schema, text: string): Slice {
  return new Slice(schema.nodeFromJSON(toDocument(text)).content, 1, 1)
}

/** As it is sent and kept. A file that is still being copied isn't in it. */
export function toText(content: Node | Fragment): string {
  const lines: string[] = []
  content.forEach(paragraph => {
    let line = ''
    paragraph.forEach(node => {
      if (node.type.name !== FILE) line += node.text ?? ''
      else if (node.attrs.path) line += referenceTo(node.attrs.path)
    })
    lines.push(line)
  })
  return lines.join('\n')
}
