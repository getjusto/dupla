import {FolderInput} from 'lucide-react'
import {useEffect, useRef, useState} from 'react'
import {DropArea, DropLabel} from '../components/DropArea.tsx'
import {MenuSeparator} from '../components/Menu.tsx'
import {ScrollArea} from '../components/ScrollArea.tsx'
import {useGrowing} from '../components/useGrowing.ts'
import {copy} from '../copy.ts'
import {attachablesOf, readClipboard} from '../lib/attachments.ts'
import {isFolder} from '../lib/files.ts'
import {useMenuAction} from '../lib/menu.ts'
import {panel} from '../lib/panelStore.ts'
import {usePreference} from '../lib/preference.ts'
import {RESULTS} from '../lib/references.ts'
import {contentsOf, folderNames, foldersCalled, inOrder} from '../lib/results.ts'
import {useUnseenResults} from '../lib/resultsStore.ts'
import {matches} from '../lib/search.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {Empty} from '../panel/Panel.tsx'
import type {WorkspaceFile} from '../types/index.ts'
import {BrowserBar} from './BrowserBar.tsx'
import {DragTip} from './DragTip.tsx'
import {EmptyFiles} from './EmptyFiles.tsx'
import {FileItem, FolderItem} from './FileItem.tsx'
import {FileMenuItems} from './FileMenu.tsx'
import {FilePicture, type Layout} from './FilePicture.tsx'
import {FolderItems, FolderLookItems} from './FolderItems.tsx'
import {folderLabel, useFileActions} from './fileActions.ts'
import {useFileOrder} from './fileOrder.ts'
import {kindOf, sizeText} from './formats.ts'
import {isOfKind, KindFilter, type KindGroup} from './KindFilter.tsx'
import {comeWithKeyboard, takeKeyboardVisit} from './keyboardVisit.ts'
import {SelectionBar} from './SelectionBar.tsx'
import {FILE_ATTRIBUTE, useFileKeys} from './useFileKeys.ts'
import {useFolderDrop} from './useFolderDrop.ts'
import {useSelection} from './useSelection.ts'

/** The files that are drawn at once. */
const STEP = 120

/** A folder of what the assistant has made. */
export function FileBrowser({
  chatId,
  files,
  folder,
  returnedFrom,
  current,
}: {
  chatId: string
  /** All of them, the last one first. */
  files: WorkspaceFile[]
  folder: string
  /** The one that was on the screen before going back here. */
  returnedFrom: string | null
  /** The one that is open beside the list, which is a narrow column then. */
  current: string | null
}) {
  const [wantedLayout, setLayout] = usePreference<Layout>('filesLayout', ['grid', 'list'])
  const layout = current ? 'list' : wantedLayout
  const [order, setOrder] = useFileOrder()
  /** `null` while the person isn't looking for something. */
  const [search, setSearch] = useState<string | null>(null)
  const [kind, setKind] = useState<KindGroup | null>(null)
  /** The one that is getting another name. */
  const [renaming, setRenaming] = useState<string | null>(null)
  const {createFolder, leave} = useFileActions()
  const picking = useRef<HTMLInputElement>(null)
  const unseen = useUnseenResults()
  const {zone, isOver, isUseful, isMove} = useFolderDrop(folder)
  const label = folderLabel(folder)

  /** Looking for something goes through every folder. */
  const isSearching = search !== null && (search.trim() !== '' || kind !== null)
  const onlyFiles = files.filter(({path}) => !isFolder(path))
  const found = isSearching
    ? {
        folders: kind === null ? foldersCalled(files, search) : [],
        files: onlyFiles.filter(
          ({path}) => isOfKind(path, kind) && matches(path.slice(RESULTS.length), search),
        ),
      }
    : contentsOf(files, folder)

  const folders = inOrder(found.folders, order)
  const shown = inOrder(found.files, order)
  const selection = useSelection([
    ...folders.map(({path}) => `${path}/`),
    ...shown.map(({path}) => path),
  ])
  const list = useRef<HTMLUListElement>(null)
  const {shown: drawn, more} = useGrowing(
    `${folder}:${search}:${kind}:${order}`,
    shown.length,
    STEP,
  )
  const pressKey = useFileKeys({
    folder,
    selection,
    onRename: setRenaming,
    onGoTo: folder => folder && panel.openFiles(chatId, folder),
  })
  const focusFirst = () => list.current?.querySelector<HTMLElement>(`[${FILE_ATTRIBUTE}]`)?.focus()
  // The list is already here: the shortcut takes the keyboard to it.
  useMenuAction('files', () => {
    if (takeKeyboardVisit()) focusFirst()
  })
  const open = (path: string, isByKeyboard: boolean) => {
    comeWithKeyboard(isByKeyboard)
    panel.openFiles(chatId, path)
  }
  // The one that is open is seen in the list.
  useEffect(() => {
    if (!current) return
    list.current?.querySelector('[aria-current]')?.scrollIntoView({block: 'nearest'})
  }, [current])
  // It goes on where it was: in the same place, and with the keyboard on it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when it appears
  useEffect(() => {
    if (current) return
    const items = list.current?.querySelectorAll<HTMLElement>(`[${FILE_ATTRIBUTE}]`)
    const isIt = (item: HTMLElement) =>
      item.getAttribute(FILE_ATTRIBUTE)?.replace(/\/$/, '') === returnedFrom
    const known = [...(items ?? [])].find(isIt)
    const next = takeKeyboardVisit() ? (known ?? items?.[0]) : known
    next?.focus()
  }, [returnedFrom])

  const addFolder = async () => {
    setSearch(null)
    const path = await createFolder(folder)
    if (path) setRenaming(`${path}/`)
  }
  const pickFiles = () => picking.current?.click()

  /** The menu of one of the chosen ones is for all of them. */
  const chosenWith = (path: string) => (selection.has(path) ? selection.paths : [path])

  return (
    <ContextMenu
      items={
        <>
          <FolderItems folder={folder} onNewFolder={addFolder} onAdd={pickFiles} />
          {folders.length || shown.length ? (
            <>
              <MenuSeparator />
              <FolderLookItems
                layout={current ? null : layout}
                onLayout={setLayout}
                order={order}
                onOrder={setOrder}
                onSelectAll={selection.selectAll}
              />
            </>
          ) : null}
        </>
      }
    >
      <div
        className="flex min-h-0 flex-1 flex-col"
        onPaste={event => {
          const {files} = readClipboard(event.clipboardData)
          // What is pasted in a box is text for it.
          if (!files.length || event.target instanceof HTMLInputElement) return
          event.preventDefault()
          leave(files, folder)
        }}
        {...zone}
      >
        <BrowserBar
          chatId={chatId}
          folder={folder}
          search={search}
          onSearch={search => {
            setSearch(search)
            if (search === null) setKind(null)
          }}
          onLeaveSearch={focusFirst}
          layout={current ? null : layout}
          onLayout={setLayout}
          order={order}
          onOrder={setOrder}
          onNewFolder={addFolder}
          onAdd={pickFiles}
        />
        <input
          ref={picking}
          type="file"
          multiple
          hidden
          onChange={({target}) => {
            leave(attachablesOf(target.files ?? []), folder)
            // The same file can be chosen again.
            target.value = ''
          }}
        />
        {search === null ? null : (
          <KindFilter paths={onlyFiles.map(({path}) => path)} value={kind} onChange={setKind} />
        )}
        <div className="relative flex min-h-0 flex-1 flex-col">
          {isUseful ? (
            <DropArea isOver={isOver}>
              <DropLabel icon={<FolderInput className="size-4 shrink-0" />}>
                {isMove ? copy.drop.moveTo(label) : copy.drop.toFolder(label)}
              </DropLabel>
            </DropArea>
          ) : null}
          {selection.paths.length ? (
            <ContextMenu items={<FileMenuItems paths={selection.paths} onRename={setRenaming} />}>
              <SelectionBar paths={selection.paths} onDone={selection.clear} />
            </ContextMenu>
          ) : null}
          {found.files.length || found.folders.length ? (
            <ScrollArea
              key={folder}
              className={`flex-1 p-2 ${selection.paths.length ? 'pb-18' : ''}`}
            >
              <ul
                ref={list}
                role="list"
                onKeyDown={pressKey}
                className={
                  layout === 'grid'
                    ? 'grid grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-1'
                    : ''
                }
              >
                {folders.map(folder => {
                  const path = `${folder.path}/`
                  return (
                    <li key={path}>
                      <ContextMenu
                        items={<FileMenuItems paths={chosenWith(path)} onRename={setRenaming} />}
                      >
                        <FolderItem
                          layout={layout}
                          folder={folder}
                          search={search ?? ''}
                          selection={selection}
                          isNew={folder.newest.some(({path}) => unseen.has(path))}
                          isRenaming={renaming === path}
                          onRenamed={() => setRenaming(null)}
                          onOpen={isByKeyboard => open(folder.path, isByKeyboard)}
                        />
                      </ContextMenu>
                    </li>
                  )
                })}
                {shown.slice(0, drawn).map(({path, size, modifiedAt}) => (
                  <li key={path}>
                    <ContextMenu
                      items={<FileMenuItems paths={chosenWith(path)} onRename={setRenaming} />}
                    >
                      <FileItem
                        layout={layout}
                        path={path}
                        selection={selection}
                        picture={<FilePicture layout={layout} path={path} version={modifiedAt} />}
                        detail={[
                          ...(isSearching ? folderNames(path).slice(-1) : [kindOf(path)]),
                          sizeText(size),
                        ].join(' · ')}
                        modifiedAt={modifiedAt}
                        search={search ?? ''}
                        isNew={unseen.has(path)}
                        isCurrent={path === current}
                        isRenaming={renaming === path}
                        onRenamed={() => setRenaming(null)}
                        onOpen={isByKeyboard => open(path, isByKeyboard)}
                      />
                    </ContextMenu>
                  </li>
                ))}
                {drawn < shown.length ? <li ref={more} className="h-24" /> : null}
              </ul>
            </ScrollArea>
          ) : isSearching ? (
            <p className="px-5 pt-4 text-sm text-muted-foreground">{copy.panel.noFilesFound}</p>
          ) : folder === RESULTS ? (
            <EmptyFiles chatId={chatId} onAdd={pickFiles} />
          ) : (
            <Empty title={copy.files.emptyFolder} body={copy.files.emptyFolderBody} />
          )}
        </div>
        {files.length && !current ? <DragTip /> : null}
      </div>
    </ContextMenu>
  )
}
