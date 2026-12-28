/**
 * The files a message names, each one a Markdown link where the person put it, as in T3 Code:
 * `[menu.pdf](attachments/menu.pdf)`. The text is all there is of them: a draft, a copied message
 * and one that is sent again keep their files without anything else.
 */
import {fileName} from './files.ts'

/** The folders of a workspace that a message can name (`files.rs`). */
export const ATTACHMENTS = 'attachments'
export const RESULTS = 'out'

/** The folder that has a file or another folder. */
export function parentOf(path: string): string {
  return path.replace(/\/$/, '').split('/').slice(0, -1).join('/')
}

export type MessagePart = string | {path: string}

/** Between `<` and `>`, the path can have spaces and parentheses. */
const LINK = /\[(?:\\.|[^[\]\\\n])+\]\((?:<((?:\\.|[^<>\\\n])+)>|([^\s<>()\\]+))\)/g
const SIMPLE_PATH = /^[^\s<>()\\]+$/

export function referenceTo(path: string): string {
  const name = fileName(path).replace(/[[\]\\]/g, '\\$&')
  const address = SIMPLE_PATH.test(path) ? path : `<${path.replace(/[<>\\]/g, '\\$&')}>`
  return `[${name}](${address})`
}

function isInWorkspace(path: string): boolean {
  const [folder, ...rest] = path.split('/')
  return (folder === ATTACHMENTS || folder === RESULTS) && rest.length > 0 && !rest.includes('..')
}

/** The text of a message and its files, in order. */
export function messageParts(text: string): MessagePart[] {
  const parts: MessagePart[] = []
  let end = 0
  for (const match of text.matchAll(LINK)) {
    const path = (match[1] ?? match[2] ?? '').replace(/\\(.)/g, '$1')
    // Any other link is what the person wrote.
    if (!isInWorkspace(path)) continue
    if (match.index > end) parts.push(text.slice(end, match.index))
    parts.push({path})
    end = match.index + match[0].length
  }
  if (end < text.length) parts.push(text.slice(end))
  return parts
}

/** The paths of the files of a message, each one once. */
export function filesIn(text: string): string[] {
  const files = messageParts(text).filter(part => typeof part !== 'string')
  return [...new Set(files.map(({path}) => path))]
}

/** A message with only the names of its files. */
export function withFileNames(text: string): string {
  const parts = messageParts(text)
  return parts.map(part => (typeof part === 'string' ? part : fileName(part.path))).join('')
}
