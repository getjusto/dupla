/**
 * What the person drops, pastes or chooses for a message, and how it gets to the workspace. When
 * a paste is a file and when it is text follows T3 Code.
 */
import {copy} from '../copy.ts'
import {app, toAppError} from './app.ts'
import {isImage} from './files.ts'

/** Something to attach, which isn't in the workspace yet. */
export type Attachable =
  {name: string; file: File} | {name: string; folder: FileSystemDirectoryEntry}

/** A longer text goes as a file: in the box nobody could read around it. */
const LONG_TEXT_BYTES = 32 * 1024
/** What fits in a call. */
const PART_BYTES = 4 * 1024 * 1024
/** How WebKit names a picture that never was a file. */
const UNNAMED_IMAGE = 'image.png'

export function attachablesOf(files: Iterable<File>): Attachable[] {
  return [...files].map(file => ({
    name: file.name && file.name !== UNNAMED_IMAGE ? file.name : copy.chat.pastedImage,
    file,
  }))
}

/** The files of a drop or a paste. It has to be read while its event lasts. */
export function readTransfer(data: DataTransfer): Attachable[] {
  return [...data.items]
    .filter(({kind}) => kind === 'file')
    .flatMap(item => {
      const entry = item.webkitGetAsEntry()
      if (entry?.isDirectory) {
        return [{name: entry.name, folder: entry as FileSystemDirectoryEntry}]
      }
      const file = item.getAsFile()
      return file ? attachablesOf([file]) : []
    })
}

/** What a paste brings to a message: files, text or both. */
export function readClipboard(data: DataTransfer): {files: Attachable[]; text: string} {
  const text = data.getData('text/plain').replaceAll(/\r\n?/g, '\n')
  const files = readTransfer(data)
  if (!files.length) {
    if (new Blob([text]).size < LONG_TEXT_BYTES) return {files, text}
    return {files: [{name: copy.chat.pastedText, file: new File([text], '')}], text: ''}
  }
  // Finder adds the names of the files.
  const names = new Set([...data.files].map(({name}) => name))
  const lines = text.split('\n').filter(line => line.trim())
  if (lines.every(line => names.has(line.split('/').at(-1) ?? ''))) return {files, text: ''}
  const {body} = new DOMParser().parseFromString(data.getData('text/html'), 'text/html')
  // Word and Excel add a picture of the text.
  if (!body.querySelector('img')) return {files: [], text}
  // A picture copied from a page brings its address, and a message with pictures, its words.
  if (!body.textContent?.trim()) return {files, text: ''}
  return {files: files.filter(({name}) => isImage(name)), text}
}

/**
 * Copies something to the attachments of a workspace, or to the folder `inside` of the results.
 * Answers its path, `/` ended if a folder. `progress` gets how much of a file is copied, up to 1.
 */
export async function attach(
  workspaceId: string,
  attachable: Attachable,
  {inside = null, progress}: {inside?: string | null; progress?: (part: number) => void} = {},
): Promise<string> {
  try {
    return await copyTo(workspaceId, inside, attachable, progress)
  } catch (error) {
    // Also when WebKit can't read it, which isn't an error of the app.
    throw {code: 'attachmentFailed', detail: toAppError(error).detail}
  }
}

async function copyTo(
  workspaceId: string,
  inside: string | null,
  attachable: Attachable,
  progress?: (part: number) => void,
): Promise<string> {
  if ('folder' in attachable) {
    const path = await app.createAttachment(workspaceId, inside, attachable.name, true)
    for (const child of await childrenOf(attachable.folder)) {
      await copyTo(workspaceId, path, child)
    }
    return `${path}/`
  }
  const {name, file} = attachable
  const path = await app.createAttachment(workspaceId, inside, name, false)
  for (let start = 0; start < file.size; start += PART_BYTES) {
    const part = await file.slice(start, start + PART_BYTES).arrayBuffer()
    await app.writeAttachment(workspaceId, path, part)
    progress?.(Math.min(1, (start + PART_BYTES) / file.size))
  }
  return app.finishAttachment(workspaceId, path)
}

async function childrenOf(folder: FileSystemDirectoryEntry): Promise<Attachable[]> {
  const reader = folder.createReader()
  const children: FileSystemEntry[] = []
  // It answers a part of them each time, until there are none.
  for (;;) {
    const some = await new Promise<FileSystemEntry[]>((resolve, reject) =>
      reader.readEntries(resolve, reject),
    )
    if (!some.length) break
    children.push(...some)
  }
  const visible = children.filter(({name}) => !name.startsWith('.'))
  return Promise.all(
    visible.map(async entry => {
      if (entry.isDirectory) return {name: entry.name, folder: entry as FileSystemDirectoryEntry}
      const file = await new Promise<File>((resolve, reject) =>
        (entry as FileSystemFileEntry).file(resolve, reject),
      )
      return {name: entry.name, file}
    }),
  )
}
