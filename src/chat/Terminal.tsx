import {FitAddon} from '@xterm/addon-fit'
import {Terminal as Xterm} from '@xterm/xterm'
import {ClipboardPaste, Copy, Eraser, TextSelect} from 'lucide-react'
import {type RefObject, useEffect, useRef, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app, onAppEvent, toAppError} from '../lib/app.ts'
import {ContextMenu, useAfterMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import type {AppError, AppEvent, TerminalOutput} from '../types/index.ts'

const THEME = {
  background: '#ffffff',
  foreground: '#18181b',
  cursor: '#18181b',
  cursorAccent: '#ffffff',
  selectionBackground: '#bfdbfe',
}

function decode({data}: TerminalOutput): Uint8Array {
  return Uint8Array.from(atob(data), character => character.charCodeAt(0))
}

/** Shows the terminal of a chat in `container`, and opens it if needed. `detach` stops showing it. */
function attachTerminal(
  container: HTMLElement,
  chatId: string,
  {onExit, onError}: {onExit: () => void; onError: (error: AppError) => void},
): {terminal: Xterm; detach: () => void} {
  const terminal = new Xterm({
    fontFamily: 'ui-monospace, "SF Mono", Menlo, monospace',
    fontSize: 12.5,
    lineHeight: 1.25,
    cursorBlink: true,
    theme: THEME,
    // The menu is for what the person selected.
    rightClickSelectsWord: false,
    // Readable even when the program assumes a dark background.
    minimumContrastRatio: 4.5,
  })
  const fit = new FitAddon()
  terminal.loadAddon(fit)
  terminal.open(container)
  fit.fit()

  /** Bytes already shown: a piece can come both as an event and in the answer. */
  let shown = 0
  const write = (output: TerminalOutput) => {
    const bytes = decode(output)
    if (output.offset + bytes.length <= shown) return
    terminal.write(bytes)
    shown = output.offset + bytes.length
  }
  /** What happens before knowing what it wrote until now. `null` once it is known. */
  let early: AppEvent[] | null = []
  const handle = (event: AppEvent) => {
    if (event.type !== 'terminalOutput' && event.type !== 'terminalExited') return
    if (event.chatId !== chatId) return
    if (early) early.push(event)
    else if (event.type === 'terminalOutput') write(event.output)
    else onExit()
  }

  const stopEvents = onAppEvent(handle)
  const input = terminal.onData(text => {
    if (!early) app.writeTerminal(chatId, text)
  })
  const resizer = new ResizeObserver(() => {
    fit.fit()
    if (!early) app.resizeTerminal(chatId, terminal.cols, terminal.rows)
  })
  resizer.observe(container)

  let isDetached = false
  app.openTerminal(chatId, terminal.cols, terminal.rows).then(
    output => {
      if (isDetached) return
      write(output)
      const events = early ?? []
      early = null
      for (const event of events) handle(event)
      terminal.focus()
    },
    error => {
      if (!isDetached) onError(toAppError(error))
    },
  )
  const detach = () => {
    isDetached = true
    resizer.disconnect()
    input.dispose()
    stopEvents()
    terminal.dispose()
  }
  return {terminal, detach}
}

/**
 * The original Claude Code interface, with the workspace's connections. It goes on working while
 * the person looks at something else.
 */
export function Terminal({chatId, onError}: {chatId: string; onError: (error: AppError) => void}) {
  const container = useRef<HTMLDivElement>(null)
  const shown = useRef<Xterm | null>(null)
  const [run, setRun] = useState(1)
  const [hasExited, setHasExited] = useState(false)

  // biome-ignore lint/correctness/useExhaustiveDependencies: `run` starts it again
  useEffect(() => {
    const element = container.current
    if (!element) return
    setHasExited(false)
    const {terminal, detach} = attachTerminal(element, chatId, {
      onExit: () => setHasExited(true),
      onError,
    })
    shown.current = terminal
    return () => {
      shown.current = null
      detach()
    }
  }, [chatId, run, onError])

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ContextMenu items={<TerminalItems terminal={shown} />}>
        <div ref={container} className="min-h-0 flex-1 overflow-hidden px-4 py-3" />
      </ContextMenu>
      {hasExited ? (
        <div className="flex items-center justify-between gap-3 border-t border-zinc-950/8 px-4 py-2.5 text-sm text-muted-foreground">
          {copy.chat.terminalClosed}
          <Button onClick={() => setRun(run + 1)}>{copy.chat.reopenTerminal}</Button>
        </div>
      ) : null}
    </div>
  )
}

function TerminalItems({terminal}: {terminal: RefObject<Xterm | null>}) {
  const after = useAfterMenu()
  const selected = terminal.current?.getSelection() ?? ''
  return (
    <>
      <MenuItem
        icon={<Copy className="size-4" />}
        keys="⌘C"
        isDisabled={!selected}
        onSelect={() => copyText(selected)}
      >
        {copy.files.copy}
      </MenuItem>
      <MenuItem
        icon={<ClipboardPaste className="size-4" />}
        keys="⌘V"
        onSelect={() =>
          after(() => {
            terminal.current?.focus()
            app.edit('paste')
          })
        }
      >
        {copy.menu.paste}
      </MenuItem>
      <MenuItem
        icon={<TextSelect className="size-4" />}
        onSelect={() => terminal.current?.selectAll()}
      >
        {copy.menu.selectAll}
      </MenuItem>
      <MenuItem icon={<Eraser className="size-4" />} onSelect={() => terminal.current?.clear()}>
        {copy.menu.clearScreen}
      </MenuItem>
    </>
  )
}
