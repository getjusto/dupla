import {ArrowLeft, FolderPlus, Link2} from 'lucide-react'
import {type FormEvent, useId, useState} from 'react'
import appIcon from '../../src-tauri/icons/128x128@2x.png'
import {Button, IconButton} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {JustoLogo} from '../components/JustoLogo.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {isWindows} from '../lib/system.ts'
import {useAction} from '../lib/useAction.ts'
import type {InstallLink} from '../types/index.ts'

type Mode = 'local' | 'platform'

/** The first screen, and the one to add another project (local or from a platform). */
export function Welcome({
  onLink,
  onCreated,
  onBack,
}: {
  onLink: (link: InstallLink) => void
  onCreated: (workspaceId: string) => void
  /** `null` when there is nothing to go back to. */
  onBack: (() => void) | null
}) {
  const {updateWorkspace} = useApp()
  const [mode, setMode] = useState<Mode>('local')
  const [name, setName] = useState('')
  const [url, setUrl] = useState('')
  const [link, setLink] = useState('')
  const nameId = useId()
  const urlId = useId()
  const linkId = useId()
  const local = useAction()
  const platform = useAction()

  const createLocal = (event: FormEvent) => {
    event.preventDefault()
    local.run(async () => {
      const workspace = await app.createLocalProject({
        name,
        adminUrl: url.trim() || null,
        siteUrl: null,
      })
      updateWorkspace(workspace)
      onCreated(workspace.id)
    })
  }

  const openPlatform = (event: FormEvent) => {
    event.preventDefault()
    platform.run(async () => onLink(await app.readLink(link)))
  }

  return (
    <main className="flex h-full flex-col">
      <div
        data-tauri-drag-region
        className={`flex shrink-0 items-center ${isWindows ? 'h-10 pl-2' : 'h-16 pl-22'}`}
      >
        {onBack ? (
          <IconButton label={copy.common.back} onClick={onBack}>
            <ArrowLeft className="size-4" />
          </IconButton>
        ) : null}
      </div>
      <div className="flex min-h-0 flex-1 overflow-y-auto px-6 pb-6">
        <div className="m-auto flex w-full max-w-md flex-col gap-6">
          <div className="flex flex-col items-center gap-4 text-center">
            <img src={appIcon} alt="" className="size-16" />
            <div className="flex flex-col gap-1.5">
              <h1 className="text-2xl font-semibold tracking-tight text-balance">
                {onBack ? copy.welcome.addTitle : copy.welcome.title}
              </h1>
              <p className="text-sm text-balance text-muted-foreground">{copy.welcome.subtitle}</p>
            </div>
          </div>

          <div className="flex flex-col gap-5 rounded-2xl bg-card p-5 shadow-card">
            <div role="tablist" className="grid grid-cols-2 gap-1 rounded-xl bg-canvas p-1 text-sm">
              <button
                type="button"
                role="tab"
                aria-selected={mode === 'local'}
                onClick={() => setMode('local')}
                className="flex h-8 items-center justify-center gap-2 rounded-lg font-medium text-muted-foreground transition-colors hover:text-foreground aria-selected:bg-card aria-selected:text-foreground aria-selected:shadow-card"
              >
                <FolderPlus className="size-4" />
                {copy.welcome.localTab}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={mode === 'platform'}
                onClick={() => setMode('platform')}
                className="flex h-8 items-center justify-center gap-2 rounded-lg font-medium text-muted-foreground transition-colors hover:text-foreground aria-selected:bg-card aria-selected:text-foreground aria-selected:shadow-card"
              >
                <Link2 className="size-4" />
                {copy.welcome.platformTab}
              </button>
            </div>

            {mode === 'local' ? (
              <form onSubmit={createLocal} className="flex flex-col gap-4">
                <p className="text-sm text-pretty text-muted-foreground">
                  {copy.welcome.localHint}
                </p>
                <div className="flex flex-col gap-1.5">
                  <label htmlFor={nameId} className="text-xs font-medium text-muted-foreground">
                    {copy.welcome.nameLabel}
                  </label>
                  <input
                    id={nameId}
                    type="text"
                    name="name"
                    autoComplete="off"
                    placeholder={copy.welcome.namePlaceholder}
                    value={name}
                    onChange={event => setName(event.target.value)}
                    className="h-10 rounded-xl border border-zinc-950/10 bg-white px-3.5 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
                  />
                </div>
                <div className="flex flex-col gap-1.5">
                  <label htmlFor={urlId} className="text-xs font-medium text-muted-foreground">
                    {copy.welcome.adminUrlLabel}
                  </label>
                  <input
                    id={urlId}
                    type="text"
                    name="url"
                    autoComplete="off"
                    spellCheck={false}
                    placeholder={copy.welcome.adminUrlPlaceholder}
                    value={url}
                    onChange={event => setUrl(event.target.value)}
                    className="h-10 rounded-xl border border-zinc-950/10 bg-white px-3.5 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
                  />
                </div>
                {local.error ? <ErrorNotice error={local.error} /> : null}
                <Button
                  variant="primary"
                  type="submit"
                  disabled={!name.trim() || local.isRunning}
                  className="h-10 justify-center"
                >
                  {copy.welcome.create}
                </Button>
              </form>
            ) : (
              <form onSubmit={openPlatform} className="flex flex-col gap-4">
                <p className="text-sm text-pretty text-muted-foreground">
                  {copy.welcome.platformHint}
                </p>
                <div className="flex flex-col gap-1.5">
                  <label htmlFor={linkId} className="text-xs font-medium text-muted-foreground">
                    {copy.welcome.linkLabel}
                  </label>
                  <input
                    id={linkId}
                    type="text"
                    name="link"
                    autoComplete="off"
                    spellCheck={false}
                    placeholder={copy.welcome.linkPlaceholder}
                    value={link}
                    onChange={event => setLink(event.target.value)}
                    className="h-10 rounded-xl border border-zinc-950/10 bg-white px-3.5 text-sm outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
                  />
                </div>
                {platform.error ? <ErrorNotice error={platform.error} /> : null}
                <Button
                  variant="primary"
                  type="submit"
                  disabled={!link.trim() || platform.isRunning}
                  className="h-10 justify-center"
                >
                  {copy.welcome.continue}
                </Button>
              </form>
            )}
          </div>
          <JustoLogo className="h-4 self-center text-foreground/45" />
        </div>
      </div>
    </main>
  )
}
