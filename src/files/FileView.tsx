import {ArrowLeftRight, Download, Ellipsis, MessageSquarePlus} from 'lucide-react'
import {useEffect, useEffectEvent, useMemo, useRef, useState} from 'react'
import {Button, IconButton} from '../components/Button.tsx'
import {CopyButton} from '../components/CopyButton.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {FileIcon} from '../components/FileIcon.tsx'
import {Menu, MenuItem, Submenu} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app, toAppError} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {attach} from '../lib/attachments.ts'
import {extensionOf, fileName} from '../lib/files.ts'
import {useMenuAction} from '../lib/menu.ts'
import {notify} from '../lib/notices.ts'
import {panel} from '../lib/panelStore.ts'
import {parentOf, referenceTo} from '../lib/references.ts'
import {isResult} from '../lib/results.ts'
import {seeResults, useUnseenResults} from '../lib/resultsStore.ts'
import {hasShortcutKey} from '../lib/system.ts'
import {useThumbnail} from '../lib/thumbnails.ts'
import {AskAboutContext, shortText} from '../menus/askAbout.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {askInMessage} from '../menus/PageItems.tsx'
import type {MenuPlace} from '../menus/place.ts'
import {fileDocument, isPrintable} from '../print/documents.tsx'
import type {AppError, FileVersion, WorkspaceFile} from '../types/index.ts'
import {AskAboutText} from './AskAboutText.tsx'
import {CompareViewer} from './CompareViewer.tsx'
import {FileContent} from './FileContent.tsx'
import {FileFooter} from './FileFooter.tsx'
import {FileMenuItems} from './FileMenu.tsx'
import {FilePath} from './FilePath.tsx'
import {FirstPage} from './FirstPage.tsx'
import {useFileActions} from './fileActions.ts'
import {type Format, formatOf, MIME_TYPES} from './formats.ts'
import {MediaViewer} from './MediaViewer.tsx'
import {NameInput} from './NameInput.tsx'
import {DocumentViewer, SheetsViewer} from './OfficeViewer.tsx'
import {useVersions} from './useVersions.ts'
import {VersionBar, VersionPicker} from './VersionPicker.tsx'

/** Their text can be copied. */
const TEXT_FORMATS: Format[] = ['table', 'markdown', 'html', 'text']

/** The rest is read by the app, or by another program. */
function isReadHere(format: Format): boolean {
  return !['other', 'sheets', 'document', 'video', 'audio'].includes(format)
}

/** A file, with where it is and what can be done with it. */
export function FileView({
  chatId,
  path,
  file,
  siblings = [],
  isBesideList = false,
}: {
  chatId: string
  path: string
  /** What is known of it, if it is one of the assistant's. */
  file?: WorkspaceFile | undefined
  /** The files of its folder, in the order of the list. */
  siblings?: string[]
  /** The list of its folder is at its left: it says the way here. */
  isBesideList?: boolean
}) {
  const modifiedAt = file?.modifiedAt
  const versions = useVersions(path, modifiedAt)
  /** `null` shows it as it is now. */
  const [chosen, setChosen] = useState<FileVersion | null>(null)
  const [isComparing, setIsComparing] = useState(false)
  const versionId = chosen?.id
  const workspace = useWorkspace()
  const {download, restore, print} = useFileActions()
  const format = formatOf(path)
  useMenuAction('print', () => {
    if (isPrintable(path)) print(() => fileDocument(workspace.id, path))
  })
  const [content, setContent] = useState<ArrayBuffer | null>(null)
  const [error, setError] = useState<AppError | null>(null)
  const [isRenaming, setIsRenaming] = useState(false)
  const [measure, setMeasure] = useState<string | null>(null)
  const frame = useRef<HTMLDivElement>(null)

  // The assistant changed it while the person looks at it.
  const isChanged = useUnseenResults().has(path)
  const firstSeen = useRef(modifiedAt)
  const tellChange = useEffectEvent(async () => {
    seeResults(workspace.id, path)
    if (modifiedAt === firstSeen.current) return
    const [before] = await app.fileVersions(workspace.id, path).catch(() => [])
    notify({
      text: copy.versions.justChanged,
      ...(before && {
        action: {
          label: format === 'image' ? copy.versions.compare : copy.versions.seeBefore,
          run: () => {
            choose(before)
            setIsComparing(format === 'image')
          },
        },
      }),
    })
  })
  // biome-ignore lint/correctness/useExhaustiveDependencies: each change is told
  useEffect(() => {
    if (isChanged) tellChange()
  }, [isChanged, modifiedAt])

  // The arrows go through the files of the folder as soon as one is open.
  useEffect(() => {
    // Unless the person is writing.
    if (!document.activeElement?.closest('input,textarea,[contenteditable=true]')) {
      frame.current?.focus()
    }
  }, [])
  const step = (key: string) => {
    const index = siblings.indexOf(path)
    const [previous, next] = [siblings[index - 1], siblings[index + 1]]
    const other = isBesideList
      ? {ArrowLeft: previous, ArrowUp: previous, ArrowRight: next, ArrowDown: next}[key]
      : {ArrowLeft: previous, ArrowRight: next}[key]
    if (index >= 0 && other) panel.openFiles(chatId, other)
    if (index >= 0 && key === 'Escape') panel.openFiles(chatId, parentOf(path))
  }

  // biome-ignore lint/correctness/useExhaustiveDependencies: another version has other content
  useEffect(() => {
    if (!isReadHere(format)) return
    let isCurrent = true
    const reading = versionId
      ? app.readVersion(workspace.id, path, versionId)
      : app.readFile(workspace.id, path)
    reading.then(
      content => {
        if (!isCurrent) return
        setContent(content)
        setError(null)
      },
      failure => isCurrent && setError(toAppError(failure)),
    )
    return () => {
      isCurrent = false
    }
  }, [workspace.id, path, format, modifiedAt, versionId])

  const choose = (version: FileVersion | null) => {
    setChosen(version)
    if (!version) setIsComparing(false)
    // What was told is about how it was before this, and it would be over the bar.
    notify(null)
  }

  const ask = (request: string) => askInMessage(chatId, request)
  const askAboutText = useMemo(
    () => ({
      label: copy.files.askForChange,
      run: (text: string) =>
        askInMessage(chatId, copy.files.changeText(referenceTo(path), shortText(text))),
    }),
    [chatId, path],
  )
  /** The assistant sees the same as the person: the picture with a part of it marked. */
  const askForChangeIn = async (marked: Blob) => {
    const name = copy.files.markedName(fileName(path).replace(/\.[^.]+$/, ''))
    try {
      const reference = await attach(workspace.id, {name, file: new File([marked], name)})
      ask(copy.files.changeIn(referenceTo(path), referenceTo(reference)))
    } catch (error) {
      setError(toAppError(error))
    }
  }

  const firstPage = <FirstPage path={path} modifiedAt={modifiedAt} />
  const outside = {
    path,
    modifiedAt,
    version: versionId ?? null,
    onMeasure: setMeasure,
    fallback: firstPage,
  }

  const fileItems = (
    <FileMenuItems
      paths={[path]}
      isOpen
      onRename={isResult(path) ? () => setIsRenaming(true) : undefined}
    />
  )

  const askItem = ({selected}: MenuPlace) =>
    // A text that is selected already has its own.
    selected ? null : (
      <MenuItem
        icon={<MessageSquarePlus className="size-4" />}
        onSelect={() => ask(copy.browser.changeRequest(referenceTo(path)))}
      >
        {copy.files.askForChange}
      </MenuItem>
    )

  return (
    <AskAboutContext value={askAboutText}>
      <ContextMenu
        items={place => (
          <>
            {askItem(place)}
            {fileItems}
          </>
        )}
        // A cell or a picture has a lot of its own.
        partItems={place => (
          <>
            {askItem(place)}
            <Submenu icon={<FileIcon path={path} className="size-4" />} title={fileName(path)}>
              {fileItems}
            </Submenu>
          </>
        )}
      >
        {/* biome-ignore lint/a11y/noStaticElementInteractions: every key also has its button */}
        <div
          ref={frame}
          tabIndex={-1}
          onKeyDown={event => {
            if (event.target instanceof HTMLInputElement || hasShortcutKey(event) || event.altKey)
              return
            step(event.key)
          }}
          className="flex min-h-0 min-w-0 flex-1 flex-col outline-none"
        >
          <div className="@container flex h-10 shrink-0 items-center gap-1 border-b border-border/70 pr-2 pl-1.5">
            {isRenaming ? (
              <span className="flex min-w-0 flex-1 pl-1">
                <NameInput
                  path={path}
                  onClose={renamed => {
                    setIsRenaming(false)
                    if (renamed) panel.openFiles(chatId, renamed)
                  }}
                  className="py-0.5"
                />
              </span>
            ) : (
              <FilePath chatId={chatId} path={path} isOpenFile isAlone={isBesideList} />
            )}
            {TEXT_FORMATS.includes(format) && content ? (
              <CopyButton text={new TextDecoder().decode(content)} className="size-7" />
            ) : null}
            {/* What can't be seen can't be chosen by how it looks. */}
            {format === 'other' ? null : (
              <VersionPicker versions={versions} current={chosen} onChoose={choose} />
            )}
            {/* It would be the one of now. */}
            {chosen ? null : (
              <IconButton label={copy.files.download} onClick={() => download([path])}>
                <Download className="size-4" />
              </IconButton>
            )}
            <Menu
              align="end"
              trigger={
                <IconButton label={copy.panel.fileOptions}>
                  <Ellipsis className="size-4" />
                </IconButton>
              }
            >
              {fileItems}
            </Menu>
            <Button
              variant="primary"
              icon={<MessageSquarePlus className="size-4" />}
              onClick={() => ask(copy.browser.changeRequest(referenceTo(path)))}
              className="ml-1 @max-sm:hidden"
            >
              {copy.files.askForChange}
            </Button>
            <IconButton
              label={copy.files.askForChange}
              onClick={() => ask(copy.browser.changeRequest(referenceTo(path)))}
              className="text-primary @sm:hidden"
            >
              <MessageSquarePlus className="size-4" />
            </IconButton>
          </div>
          {chosen ? (
            <VersionBar
              version={chosen}
              onLeave={() => choose(null)}
              onRestore={() => {
                choose(null)
                restore(path, chosen)
              }}
            >
              {format === 'image' ? (
                <Button
                  icon={<ArrowLeftRight className="size-4" />}
                  aria-pressed={isComparing}
                  onClick={() => setIsComparing(!isComparing)}
                  className="order-1 aria-pressed:border-primary aria-pressed:text-primary"
                >
                  {copy.versions.compare}
                </Button>
              ) : null}
            </VersionBar>
          ) : null}
          {error ? (
            <div className="p-4">
              <ErrorNotice error={error} />
            </div>
          ) : format === 'other' ? (
            firstPage
          ) : format === 'video' || format === 'audio' ? (
            <MediaViewer {...outside} size={chosen?.size ?? file?.size} />
          ) : format === 'sheets' ? (
            <AskAboutText>
              <SheetsViewer {...outside} />
            </AskAboutText>
          ) : format === 'document' ? (
            <DocumentViewer {...outside} />
          ) : content && chosen && isComparing ? (
            <CompareViewer
              path={path}
              modifiedAt={modifiedAt}
              before={content}
              type={MIME_TYPES[extensionOf(path)] ?? ''}
            />
          ) : content ? (
            <AskAboutText>
              <FileContent
                path={path}
                content={content}
                onMeasure={setMeasure}
                onMark={chosen ? undefined : askForChangeIn}
              />
            </AskAboutText>
          ) : (
            <Arriving path={path} version={modifiedAt} />
          )}
          {file ? (
            <FileFooter
              file={chosen ? {path, size: chosen.size, modifiedAt: chosen.savedAt} : file}
              measure={measure}
              siblings={siblings}
              onOpen={path => panel.openFiles(chatId, path)}
            />
          ) : null}
        </div>
      </ContextMenu>
    </AskAboutContext>
  )
}

/** The small picture of the list, until the file itself is here: going from one to the next doesn't blink. */
function Arriving({path, version}: {path: string; version: number | undefined}) {
  const address = useThumbnail(path, version)
  return (
    <div className="flex min-h-0 flex-1 bg-canvas p-6">
      {address && formatOf(path) === 'image' ? (
        <img src={address} alt="" className="size-full object-contain" />
      ) : null}
    </div>
  )
}
