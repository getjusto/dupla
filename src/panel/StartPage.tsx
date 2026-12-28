import {ArrowRight, Search, X} from 'lucide-react'
import {type ReactNode, useEffect, useRef, useState} from 'react'
import {FileHandle} from '../components/FileHandle.tsx'
import {FileThumbnail} from '../components/FileThumbnail.tsx'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {readAddress} from '../lib/addresses.ts'
import {useWorkspace} from '../lib/appState.ts'
import {fileName, isFolder} from '../lib/files.ts'
import {useMenuAction} from '../lib/menu.ts'
import {panel} from '../lib/panelStore.ts'
import {useResults} from '../lib/resultsStore.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {LinkItems} from '../menus/LinkItems.tsx'
import {AdminIcon} from '../projects/AdminIcon.tsx'
import {ProjectLogo} from '../projects/ProjectLogo.tsx'
import {SiteIcon} from '../projects/SiteIcon.tsx'
import {useRecentPages} from './recentPages.ts'

/** Where to go, when there is nothing open: an address, the project's pages, its files or a known page. */
export function StartPage({
  chatId,
  onOpen,
  hasAddress,
}: {
  chatId: string
  /** Goes to an address or searches it. */
  onOpen: (address: string) => Promise<unknown>
  /** An empty tab already has its own box for it. */
  hasAddress: boolean
}) {
  const {id, name, logo, adminUrl, siteUrl} = useWorkspace()
  const {pages, forget} = useRecentPages(id)
  return (
    <div className="flex flex-1 flex-col items-center overflow-y-auto px-6 pt-[14%] pb-8">
      <div className="flex w-full max-w-sm flex-col gap-6">
        {hasAddress ? null : <AddressForm onOpen={onOpen} />}
        {adminUrl || siteUrl ? (
          <div className="flex flex-col gap-2">
            {adminUrl ? (
              <Tile
                icon={<AdminIcon />}
                title={copy.panel.ownAdmin}
                url={adminUrl}
                onOpen={onOpen}
              />
            ) : null}
            {siteUrl ? (
              <Tile
                icon={<ProjectLogo name={name} logo={logo} />}
                title={copy.panel.ownSite}
                url={siteUrl}
                onOpen={onOpen}
              />
            ) : null}
          </div>
        ) : null}
        <RecentFiles chatId={chatId} />
        {pages.length ? (
          <section className="flex flex-col gap-1">
            <h2 className="px-2 text-xs font-medium text-muted-foreground">{copy.panel.recent}</h2>
            <ul role="list">
              {pages.map(({url, title}) => {
                const {host, path} = readAddress(url)
                return (
                  <li key={url}>
                    <ContextMenu
                      items={
                        <>
                          <LinkItems url={url} />
                          <MenuSeparator />
                          <MenuItem icon={<X className="size-4" />} onSelect={() => forget(url)}>
                            {copy.menu.forgetPage}
                          </MenuItem>
                        </>
                      }
                    >
                      <button
                        type="button"
                        title={url}
                        onClick={() => onOpen(url)}
                        className="flex h-9 w-full items-center gap-2.5 rounded-lg px-2 text-left text-sm hover:bg-canvas data-[state=open]:bg-canvas"
                      >
                        <SiteIcon url={url} size="row" />
                        <span className="min-w-0 flex-1 truncate">{title}</span>
                        <span className="max-w-2/5 shrink-0 truncate text-xs text-muted-foreground">
                          {host}
                          {path}
                        </span>
                      </button>
                    </ContextMenu>
                  </li>
                )
              })}
            </ul>
          </section>
        ) : null}
      </div>
    </div>
  )
}

const SHOWN_FILES = 3

/** The last ones the assistant left, big enough to know them. */
function RecentFiles({chatId}: {chatId: string}) {
  const files = useResults()?.filter(({path}) => !isFolder(path)) ?? []
  return (
    <section className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between pl-2">
        <h2 className="text-xs font-medium text-muted-foreground">{copy.panel.files}</h2>
        <button
          type="button"
          onClick={() => panel.openFiles(chatId)}
          className="rounded-md px-2 py-0.5 text-xs text-muted-foreground hover:bg-canvas hover:text-foreground"
        >
          {copy.panel.seeAll}
        </button>
      </div>
      {files.length ? (
        <ul role="list" className="grid grid-cols-3 gap-2">
          {files.slice(0, SHOWN_FILES).map(({path, modifiedAt}) => (
            <li key={path} className="min-w-0">
              <FileHandle path={path}>
                <button
                  type="button"
                  title={fileName(path)}
                  onClick={() => panel.openFiles(chatId, path)}
                  className="flex w-full flex-col gap-1 rounded-lg text-left"
                >
                  <span className="flex h-24 w-full items-center justify-center rounded-lg bg-canvas ring-1 ring-zinc-950/5 transition-shadow hover:ring-zinc-950/20">
                    <FileThumbnail path={path} version={modifiedAt} size="tile" />
                  </span>
                  <span className="w-full truncate px-0.5 text-xs">{fileName(path)}</span>
                </button>
              </FileHandle>
            </li>
          ))}
        </ul>
      ) : (
        <p className="px-2 text-sm text-pretty text-muted-foreground">{copy.panel.noFilesBody}</p>
      )}
    </section>
  )
}

/** A page of the project. */
function Tile({
  icon,
  title,
  url,
  onOpen,
}: {
  icon: ReactNode
  title: string
  url: string
  onOpen: (address: string) => Promise<unknown>
}) {
  return (
    <ContextMenu items={<LinkItems url={url} />}>
      <button
        type="button"
        onClick={() => onOpen(url)}
        className="flex w-full items-center gap-2.5 rounded-xl border border-border p-2.5 text-left text-sm transition-[border-color,box-shadow] hover:border-zinc-950/20 hover:shadow-card"
      >
        {icon}
        <span className="flex min-w-0 flex-col">
          <span className="truncate font-medium">{title}</span>
          <span className="truncate text-xs text-muted-foreground">{readAddress(url).host}</span>
        </span>
      </button>
    </ContextMenu>
  )
}

function AddressForm({onOpen}: {onOpen: (address: string) => Promise<unknown>}) {
  const [address, setAddress] = useState('')
  const input = useRef<HTMLInputElement>(null)
  useEffect(() => input.current?.focus(), [])
  useMenuAction('address', () => input.current?.focus())
  useMenuAction('newTab', () => input.current?.focus())
  return (
    <form
      onSubmit={event => {
        event.preventDefault()
        if (address.trim()) onOpen(address)
      }}
      className="flex h-11 items-center gap-2.5 rounded-xl border border-zinc-950/10 bg-card pr-1.5 pl-3.5 shadow-composer focus-within:border-zinc-950/25"
    >
      <Search className="size-4 shrink-0 text-muted-foreground" />
      <input
        ref={input}
        type="text"
        name="address"
        aria-label={copy.browser.address}
        placeholder={copy.browser.address}
        spellCheck={false}
        autoComplete="off"
        value={address}
        onChange={event => setAddress(event.target.value)}
        className="min-w-0 flex-1 bg-transparent text-sm outline-none select-text placeholder:text-muted-foreground"
      />
      <button
        type="submit"
        aria-label={copy.browser.go}
        disabled={!address.trim()}
        className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground disabled:invisible"
      >
        <ArrowRight className="size-4" />
      </button>
    </form>
  )
}
