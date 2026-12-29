import {
  ArrowLeft,
  ArrowRight,
  Circle,
  CircleAlert,
  ExternalLink,
  Globe,
  Lock,
  MessageSquarePlus,
  MousePointer2,
  RotateCw,
  X,
} from 'lucide-react'
import {useEffect, useRef, useState} from 'react'
import {Button, IconButton} from '../components/Button.tsx'
import {FindBar, type FindBarHandle} from '../components/FindBar.tsx'
import {Tooltip} from '../components/Tooltip.tsx'
import {copy} from '../copy.ts'
import {readAddress} from '../lib/addresses.ts'
import {app} from '../lib/app.ts'
import {useFind} from '../lib/finding.ts'
import {useMenuAction} from '../lib/menu.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {askInMessage, PageItems} from '../menus/PageItems.tsx'
import {isForMenu} from '../menus/place.ts'
import type {BrowserTab, PageDialog} from '../types/index.ts'
import {Page} from './Page.tsx'
import {SizePicker} from './SizePicker.tsx'
import {StartPage} from './StartPage.tsx'

/** A page, with the bar to move through it. The person and the assistant use the same one. */
export function BrowserView({tab, isAssistantHere}: {tab: BrowserTab; isAssistantHere: boolean}) {
  useMenuAction('back', () => tab.canGoBack && app.moveTab(tab.id, 'back'))
  useMenuAction('forward', () => tab.canGoForward && app.moveTab(tab.id, 'forward'))
  useMenuAction('reload', () => tab.url && app.moveTab(tab.id, 'reload'))
  useMenuAction('print', () => tab.url && app.printTab(tab.id))
  useMenuAction('zoomIn', () => app.zoomTab(tab.id, 'in'))
  useMenuAction('zoomOut', () => app.zoomTab(tab.id, 'out'))
  useMenuAction('zoomReset', () => app.zoomTab(tab.id, 'reset'))
  return (
    <ContextMenu items={tab.url ? <PageItems tab={tab} /> : null}>
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="@container relative flex h-10 shrink-0 items-center gap-1 border-b border-border/70 px-2">
          <IconButton
            label={copy.browser.back}
            keys="⌘["
            disabled={!tab.canGoBack}
            onClick={() => app.moveTab(tab.id, 'back')}
          >
            <ArrowLeft className="size-4" />
          </IconButton>
          <IconButton
            label={copy.browser.forward}
            keys="⌘]"
            disabled={!tab.canGoForward}
            onClick={() => app.moveTab(tab.id, 'forward')}
          >
            <ArrowRight className="size-4" />
          </IconButton>
          <IconButton
            label={tab.isLoading ? copy.browser.stop : copy.browser.reload}
            keys="⌘R"
            disabled={!tab.url}
            onClick={() => app.moveTab(tab.id, tab.isLoading ? 'stop' : 'reload')}
          >
            {tab.isLoading ? <X className="size-4" /> : <RotateCw className="size-4" />}
          </IconButton>
          <AddressBar key={tab.id} tab={tab} isAssistantHere={isAssistantHere} />
          {tab.isRecording ? (
            <span
              role="img"
              aria-label={copy.browser.recording}
              title={copy.browser.recording}
              className="flex size-7 items-center justify-center text-error"
            >
              <Circle className="size-3 animate-pulse fill-current" />
            </span>
          ) : null}
          <IconButton
            label={copy.browser.askForChange}
            disabled={!tab.url}
            onClick={() => tab.url && askInMessage(tab.chatId, copy.browser.changeRequest(tab.url))}
          >
            <MessageSquarePlus className="size-4" />
          </IconButton>
          {tab.zoom === 1 ? null : (
            <Tooltip text={copy.browser.realZoom} keys="⌘0">
              <button
                type="button"
                onClick={() => app.zoomTab(tab.id, 'reset')}
                className="h-7 shrink-0 rounded-lg bg-canvas px-2 text-xs text-muted-foreground tabular-nums hover:text-foreground"
              >
                {Math.round(tab.zoom * 100)} %
              </button>
            </Tooltip>
          )}
          <SizePicker tab={tab} />
          <IconButton
            label={copy.browser.openOutside}
            disabled={!tab.url}
            onClick={() => tab.url && app.openWeb(tab.url)}
          >
            <ExternalLink className="size-4" />
          </IconButton>
          {tab.isLoading ? (
            <div className="absolute inset-x-0 bottom-0 h-0.5 overflow-hidden">
              <div className="h-full w-1/3 animate-[loading_1.2s_ease-in-out_infinite] rounded-full bg-primary" />
            </div>
          ) : null}
        </div>
        {tab.url ? <FindInPage tabId={tab.id} /> : null}
        {tab.dialog ? (
          <Dialog key={tab.dialog.message} tabId={tab.id} dialog={tab.dialog} />
        ) : tab.loadError ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-3 px-8 pb-16 text-center">
            <CircleAlert className="size-5 text-muted-foreground" />
            <div className="flex flex-col gap-1">
              <p className="text-sm font-medium">{copy.browser.failedTitle}</p>
              <p className="selectable text-sm text-pretty text-muted-foreground">
                {tab.loadError}
              </p>
            </div>
            <Button onClick={() => tab.url && app.navigateTab(tab.id, tab.url)}>
              {copy.common.retry}
            </Button>
          </div>
        ) : tab.url ? (
          <Page tab={tab} isAssistantHere={isAssistantHere} />
        ) : (
          <StartPage
            chatId={tab.chatId}
            hasAddress
            onOpen={address => app.navigateTab(tab.id, address)}
          />
        )}
      </div>
    </ContextMenu>
  )
}

/** Between the bar and the page: nothing can be over it. */
function FindInPage({tabId}: {tabId: string}) {
  /** `null` while it is closed. */
  const [search, setSearch] = useState<string | null>(null)
  const [hasFound, setHasFound] = useState(false)
  const bar = useRef<FindBarHandle>(null)
  useFind('panel', () => {
    if (search === null) setSearch('')
    else bar.current?.select()
  })
  const find = (text: string, isBackwards = false) =>
    app.findInTab(tabId, text.trim(), isBackwards).then(setHasFound, () => setHasFound(false))
  if (search === null) return null
  return (
    <FindBar
      ref={bar}
      label={copy.find.inPage}
      search={search}
      result={hasFound ? '' : copy.find.nothing}
      hasFound={hasFound}
      onSearch={text => {
        setSearch(text)
        setHasFound(false)
        if (text.trim()) find(text)
      }}
      onBefore={() => find(search, true)}
      onAfter={() => find(search)}
      onEnter="after"
      onClose={() => setSearch(null)}
      className="shrink-0 border-b border-border/70"
    />
  )
}

function AddressBar({tab, isAssistantHere}: {tab: BrowserTab; isAssistantHere: boolean}) {
  const input = useRef<HTMLInputElement>(null)
  /** What is being written. `null` shows where the page is. */
  const [draft, setDraft] = useState<string | null>(null)
  const [hasFailed, setHasFailed] = useState(false)
  const [isFocused, setIsFocused] = useState(false)

  useMenuAction('address', () => input.current?.focus())
  // An empty tab is for writing an address.
  const isEmpty = tab.url === null
  useEffect(() => {
    if (isEmpty) input.current?.focus()
  }, [isEmpty])

  const isWriting = draft !== null || isFocused
  return (
    <form
      className="relative mx-1 min-w-0 flex-1"
      onSubmit={event => {
        event.preventDefault()
        if (!draft?.trim()) return
        app.navigateTab(tab.id, draft).then(
          () => {
            setHasFailed(false)
            setDraft(null)
            input.current?.blur()
          },
          () => setHasFailed(true),
        )
      }}
    >
      <input
        ref={input}
        type="text"
        name="address"
        aria-label={copy.browser.address}
        aria-invalid={hasFailed || undefined}
        placeholder={copy.browser.address}
        spellCheck={false}
        autoComplete="off"
        value={draft ?? tab.url ?? ''}
        onChange={event => {
          setHasFailed(false)
          setDraft(event.target.value)
        }}
        onFocus={event => {
          const {currentTarget} = event
          // It comes back from its menu.
          if (isFocused) return
          setIsFocused(true)
          queueMicrotask(() => currentTarget.select())
        }}
        onBlur={event => {
          if (isForMenu(event)) return
          setIsFocused(false)
          setHasFailed(false)
          setDraft(null)
        }}
        onKeyDown={event => {
          if (event.key === 'Escape') event.currentTarget.blur()
        }}
        className={`h-7 w-full truncate rounded-lg bg-canvas px-3 text-sm select-text placeholder:text-muted-foreground hover:bg-accent focus:bg-card aria-invalid:text-error-foreground ${tab.url && !isWriting ? 'text-transparent selection:bg-transparent selection:text-transparent' : ''}`}
      />
      {tab.url && !isWriting ? (
        <ReadableAddress url={tab.url} isAssistantHere={isAssistantHere} />
      ) : null}
    </form>
  )
}

/** Over the box while nobody writes in it: whose page it is, before the rest. */
function ReadableAddress({url, isAssistantHere}: {url: string; isAssistantHere: boolean}) {
  const {host, path, isSecure} = readAddress(url)
  const Icon = isSecure ? Lock : Globe
  return (
    <div
      aria-hidden="true"
      className={`pointer-events-none absolute inset-0 flex items-center justify-center gap-1.5 pl-3 text-sm ${isAssistantHere ? 'pr-24' : 'pr-3'}`}
    >
      <Icon className="size-3 shrink-0 text-muted-foreground" />
      <span className="min-w-0 truncate">
        {host}
        <span className="text-muted-foreground">{path}</span>
      </span>
      {isAssistantHere ? (
        <span className="animate-fade absolute right-1 flex h-5 items-center gap-1 rounded-md bg-primary px-1.5 text-xs font-medium text-primary-foreground">
          <MousePointer2 className="size-3 fill-current" />
          {copy.browser.assistant}
        </span>
      ) : null}
    </div>
  )
}

/** A dialog of the page. It goes where the page is: nothing there can be used until it closes. */
function Dialog({tabId, dialog}: {tabId: string; dialog: PageDialog}) {
  const [text, setText] = useState(dialog.defaultText)
  const answer = (accept: boolean) =>
    app.answerPageDialog(tabId, accept, dialog.kind === 'prompt' ? text : null)
  return (
    <div className="flex flex-1 items-start justify-center bg-canvas p-6">
      <form
        className="flex w-full max-w-sm flex-col gap-3 rounded-xl border border-zinc-950/10 bg-card p-4 shadow-popup"
        onSubmit={event => {
          event.preventDefault()
          answer(true)
        }}
      >
        <h2 className="text-sm font-medium">{copy.browser.dialogTitle}</h2>
        <p className="selectable max-h-60 overflow-y-auto text-sm whitespace-pre-wrap wrap-anywhere">
          {dialog.message}
        </p>
        {dialog.kind === 'prompt' ? (
          <input
            type="text"
            aria-label={dialog.message}
            value={text}
            onChange={event => setText(event.target.value)}
            className="h-8 rounded-lg border border-input px-2.5 text-sm select-text"
          />
        ) : null}
        <div className="flex justify-end gap-2">
          {dialog.kind === 'alert' ? null : (
            <Button onClick={() => answer(false)}>{copy.common.cancel}</Button>
          )}
          <Button type="submit" variant="primary">
            {copy.browser.accept}
          </Button>
        </div>
      </form>
    </div>
  )
}
