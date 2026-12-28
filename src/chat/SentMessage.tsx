import {useContext, useState} from 'react'
import {FileChip} from '../components/FileChip.tsx'
import {FileHandle} from '../components/FileHandle.tsx'
import {fileName, isImage, useImageUrl} from '../lib/files.ts'
import {filesIn, messageParts} from '../lib/references.ts'
import {ChatContext} from './chatContext.ts'

/** What the person wrote, with its files between the words and its pictures over it. */
export function SentMessage({text}: {text: string}) {
  const {openFile} = useContext(ChatContext)
  const parts = messageParts(text)
  const images = filesIn(text).filter(isImage)
  const isOnlyImages = parts.every(part =>
    typeof part === 'string' ? !part.trim() : isImage(part.path),
  )
  return (
    <>
      {images.length ? (
        <ul role="list" className="flex flex-wrap justify-end gap-1.5">
          {images.map(path => (
            <li key={path}>
              <SentImage path={path} isAlone={images.length === 1} />
            </li>
          ))}
        </ul>
      ) : null}
      {isOnlyImages ? null : (
        <p className="selectable rounded-2xl bg-message px-3.5 py-2 text-sm leading-relaxed whitespace-pre-wrap wrap-anywhere">
          {parts.map((part, index) =>
            typeof part === 'string' ? (
              part
            ) : (
              // biome-ignore lint/suspicious/noArrayIndexKey: a sent message doesn't change
              <FileChip key={index} path={part.path} onOpen={() => openFile(part.path)} />
            ),
          )}
        </p>
      )}
    </>
  )
}

/** A picture with its own shape, always as high as the others. */
function SentImage({path, isAlone}: {path: string; isAlone: boolean}) {
  const {openFile} = useContext(ChatContext)
  const url = useImageUrl(path)
  const [isBroken, setIsBroken] = useState(false)
  if (isBroken) return <FileChip path={path} onOpen={() => openFile(path)} />
  return (
    <FileHandle path={path}>
      <button
        type="button"
        title={fileName(path)}
        aria-label={fileName(path)}
        onClick={() => openFile(path)}
        className={`block max-w-72 min-w-20 overflow-hidden rounded-xl bg-canvas ring-1 ring-zinc-950/10 transition-shadow hover:ring-zinc-950/25 ${isAlone ? 'h-40' : 'h-28'}`}
      >
        {url ? (
          <img
            src={url}
            alt=""
            draggable={false}
            onError={() => setIsBroken(true)}
            className="h-full object-cover"
          />
        ) : null}
      </button>
    </FileHandle>
  )
}
