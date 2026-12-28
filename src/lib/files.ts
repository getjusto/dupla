import {useEffect, useState} from 'react'
import {app} from './app.ts'
import {useWorkspace} from './appState.ts'

const IMAGE = /\.(png|jpe?g|webp|gif|avif|svg)$/i
const VIDEO = /\.(mp4|mov|webm)$/i

export function isFolder(path: string): boolean {
  return path.endsWith('/')
}

/** The path of a folder can end in `/`. */
export function fileName(path: string): string {
  return path.replace(/\/$/, '').split('/').at(-1) ?? path
}

/** In lower case and without the dot. */
export function extensionOf(path: string): string {
  const name = fileName(path)
  return name.includes('.') ? (name.split('.').at(-1)?.toLowerCase() ?? '') : ''
}

export function isImage(path: string): boolean {
  return IMAGE.test(path)
}

export function isVideo(path: string): boolean {
  return VIDEO.test(path)
}

/**
 * An address for an image of the workspace. `null` while it loads, or if it can't be read. It is
 * read again when `version` changes.
 */
export function useImageUrl(path: string | null, version = 0): string | null {
  const workspace = useWorkspace()
  const [url, setUrl] = useState<string | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another version is another picture
  useEffect(() => {
    if (!path) return
    let made: string | null = null
    let isCurrent = true
    app.readFile(workspace.id, path).then(
      bytes => {
        if (!isCurrent) return
        const type = extensionOf(path) === 'svg' ? 'image/svg+xml' : ''
        made = URL.createObjectURL(new Blob([bytes], {type}))
        setUrl(made)
      },
      () => {},
    )
    return () => {
      isCurrent = false
      if (made) URL.revokeObjectURL(made)
    }
  }, [workspace.id, path, version])
  return url
}

/** The text of a file of the workspace. `null` while it loads, or if it can't be read. */
export function useTextFile(path: string, version = 0): string | null {
  const workspace = useWorkspace()
  const [text, setText] = useState<string | null>(null)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another version has another text
  useEffect(() => {
    let isCurrent = true
    app.readFile(workspace.id, path).then(
      bytes => isCurrent && setText(new TextDecoder().decode(bytes)),
      () => {},
    )
    return () => {
      isCurrent = false
    }
  }, [workspace.id, path, version])
  return text
}

/** An address for `content` while the component is mounted. */
export function useObjectUrl(content: ArrayBuffer, type: string): string {
  const [url, setUrl] = useState('')
  useEffect(() => {
    const url = URL.createObjectURL(new Blob([content], {type}))
    setUrl(url)
    return () => URL.revokeObjectURL(url)
  }, [content, type])
  return url
}
