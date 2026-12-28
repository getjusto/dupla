import {type RefObject, useEffect, useLayoutEffect, useRef, useState} from 'react'
import {useWorkspace} from '../lib/appState.ts'
import {parentOf, RESULTS} from '../lib/references.ts'
import {contentsOf, inOrder} from '../lib/results.ts'
import {seeResults, useResults} from '../lib/resultsStore.ts'
import {FileBrowser} from './FileBrowser.tsx'
import {FileView} from './FileView.tsx'
import {useFileOrder} from './fileOrder.ts'

/** What the assistant has made: goes through its folders and shows each file. */
export function FilePanel({
  chatId,
  place,
  cameFrom,
}: {
  chatId: string
  place: string
  /** What was on the screen before it. */
  cameFrom: string | null
}) {
  const {id} = useWorkspace()
  const files = useResults()
  const [order] = useFileOrder()
  useEffect(() => seeResults(id, place), [id, place])
  // The marks of what is new stay while the person looks at them.
  useEffect(() => () => seeResults(id), [id])
  const frame = useRef<HTMLDivElement>(null)
  const isWide = useIsWide(frame, files !== null)
  if (!files) return null
  const file = files.find(({path}) => path === place)
  // It can have been moved or deleted, by the person or by the assistant.
  let folder = file ? parentOf(place) : place
  while (folder && folder !== RESULTS && !files.some(({path}) => path.startsWith(`${folder}/`))) {
    folder = parentOf(folder)
  }
  const siblings = file ? inOrder(contentsOf(files, folder).files, order) : []
  return (
    <div ref={frame} className="flex min-h-0 flex-1">
      {file && !isWide ? null : (
        <div
          className={`flex min-h-0 min-w-0 flex-col ${file ? 'w-72 shrink-0 border-r border-border/70' : 'flex-1'}`}
        >
          <FileBrowser
            key={folder}
            chatId={chatId}
            files={files}
            folder={folder || RESULTS}
            returnedFrom={cameFrom}
            current={file ? place : null}
          />
        </div>
      )}
      {file ? (
        <FileView
          key={place}
          chatId={chatId}
          path={place}
          file={file}
          siblings={siblings.map(({path}) => path)}
          isBesideList={isWide}
        />
      ) : null}
    </div>
  )
}

/** The list and the file fit one beside the other. */
const WIDE = 800

function useIsWide(frame: RefObject<HTMLDivElement | null>, isShown: boolean): boolean {
  const [isWide, setIsWide] = useState(false)
  // biome-ignore lint/correctness/useExhaustiveDependencies: the frame is there once it is shown
  useLayoutEffect(() => {
    const element = frame.current
    if (!element) return
    const measure = () => setIsWide(element.clientWidth >= WIDE)
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [frame, isShown])
  return isWide
}

/** A file in a tab of its own. */
export function OpenFile({chatId, path}: {chatId: string; path: string}) {
  const file = useResults()?.find(file => file.path === path)
  return <FileView key={path} chatId={chatId} path={path} file={file} />
}
