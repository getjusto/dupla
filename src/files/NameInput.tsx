import {useRef, useState} from 'react'
import {copy} from '../copy.ts'
import {extensionOf, fileName, isFolder} from '../lib/files.ts'
import {isForMenu} from '../menus/place.ts'
import {useFileActions} from './fileActions.ts'

/**
 * Changes the name of a file or a folder where it is written. What kind of file it is stays: a
 * picture with another ending wouldn't open.
 */
export function NameInput({
  path,
  onClose,
  className = '',
}: {
  path: string
  /** `renamed` is its new path, or `null` when it is still called the same. */
  onClose: (renamed: string | null) => void
  className?: string
}) {
  const {rename} = useFileActions()
  const name = fileName(path)
  const extension = isFolder(path) ? '' : extensionOf(path)
  const ending = extension ? name.slice(-extension.length - 1) : ''
  const [text, setText] = useState(name.slice(0, name.length - ending.length))
  /** Enter, Esc and leaving the box can come together: only the first one counts. */
  const isDone = useRef(false)
  /** Coming back from its menu leaves what the person had selected. */
  const isKnown = useRef(false)

  const finish = async (isWanted: boolean) => {
    if (isDone.current) return
    isDone.current = true
    const next = `${text.trim()}${ending}`
    const renamed = isWanted && text.trim() && next !== name ? await rename(path, next) : null
    // It couldn't be: the person can try another one.
    if (renamed === undefined) isDone.current = false
    else onClose(renamed)
  }

  return (
    <span
      className={`flex min-w-0 items-center rounded-md bg-card px-1 text-sm ring-2 ring-primary ${className}`}
    >
      <input
        // biome-ignore lint/a11y/noAutofocus: the person just asked to write here
        autoFocus
        type="text"
        name="file-name"
        aria-label={copy.panel.name}
        spellCheck={false}
        autoComplete="off"
        value={text}
        onFocus={event => {
          if (!isKnown.current) event.currentTarget.select()
          isKnown.current = true
        }}
        onChange={event => setText(event.target.value)}
        onBlur={event => {
          if (!isForMenu(event)) finish(true)
        }}
        onKeyDown={event => {
          event.stopPropagation()
          if (event.key === 'Enter' && !event.nativeEvent.isComposing) finish(true)
          if (event.key === 'Escape') finish(false)
        }}
        className="field-sizing-content max-w-full min-w-8 bg-transparent leading-snug outline-none select-text"
      />
      {ending ? <span className="shrink-0 text-muted-foreground">{ending}</span> : null}
    </span>
  )
}
