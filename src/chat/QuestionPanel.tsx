import {Check, ChevronDown, Copy, X} from 'lucide-react'
import {useEffect, useEffectEvent, useRef, useState} from 'react'
import {IconButton} from '../components/Button.tsx'
import {Kbd} from '../components/Kbd.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import {Markdown} from './Markdown.tsx'
import type {PendingQuestion} from './pendingQuestion.ts'

/** The moment to see what was chosen before going to the next part. */
const ADVANCE_MS = 200
const MAX_SHORTCUTS = 9

/**
 * A question of the assistant, in the message box: the options here, and any other answer where
 * the messages are written.
 */
export function QuestionPanel({pending}: {pending: PendingQuestion}) {
  const {question, index, count, answer} = pending
  const [collapsedId, setCollapsedId] = useState<string | null>(null)
  const isCollapsed = collapsedId === question.id
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  // The person can choose and write before it advances: it uses what is there then.
  const advance = useEffectEvent(() => pending.advance())

  const choose = (label: string) => {
    pending.choose(label)
    if (question.multiSelect) return
    clearTimeout(timer.current)
    timer.current = setTimeout(() => advance(), ADVANCE_MS)
  }
  // biome-ignore lint/correctness/useExhaustiveDependencies: another part doesn't wait for this one
  useEffect(() => () => clearTimeout(timer.current), [question.id])

  const chooseByKey = useEffectEvent((event: KeyboardEvent) => {
    if (isCollapsed || event.metaKey || event.repeat) return
    const isWriting =
      event.target instanceof HTMLElement &&
      event.target.closest('input,textarea,[contenteditable=true]') !== null
    // In the box a digit is text: there the option needs another key.
    if (isWriting ? event.altKey === event.ctrlKey : event.altKey || event.ctrlKey) return
    if (document.querySelector('[role=dialog],[role=alertdialog],[role=menu]')) return
    const digit = Number(/^Digit([1-9])$/.exec(event.code)?.[1])
    const option = question.options[digit - 1]
    if (!option) return
    event.preventDefault()
    choose(option.label)
  })
  useEffect(() => {
    const handle = (event: KeyboardEvent) => chooseByKey(event)
    document.addEventListener('keydown', handle)
    return () => document.removeEventListener('keydown', handle)
  }, [])

  const written = [question.question, ...question.options.map(({label}) => `- ${label}`)].join('\n')
  return (
    <ContextMenu
      items={
        <>
          <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(written)}>
            {copy.menu.copyQuestion}
          </MenuItem>
          <MenuItem icon={<X className="size-4" />} onSelect={pending.dismiss}>
            {copy.question.dismiss}
          </MenuItem>
        </>
      }
    >
      <section
        key={question.id}
        aria-label={question.header || question.question}
        // In a low window, where to answer stays below it.
        className="flex max-h-[55vh] flex-col gap-2.5 overflow-y-auto border-b border-border/70 px-4 pt-3 pb-3.5"
      >
        <div className="flex shrink-0 items-start gap-1">
          <div className="min-w-0 flex-1 pt-1">
            {isCollapsed ? (
              <p className="truncate text-sm font-medium">{question.question}</p>
            ) : (
              <Markdown text={question.question} className="text-sm font-medium" />
            )}
          </div>
          {count > 1 ? (
            <span className="shrink-0 px-1.5 pt-1.5 text-xs text-muted-foreground tabular-nums">
              {copy.question.position(index + 1, count)}
            </span>
          ) : null}
          <IconButton
            label={isCollapsed ? copy.question.show : copy.question.hide}
            aria-expanded={!isCollapsed}
            onClick={() => setCollapsedId(isCollapsed ? null : question.id)}
          >
            <ChevronDown className={`size-4 ${isCollapsed ? 'rotate-180' : ''}`} />
          </IconButton>
          <IconButton label={copy.question.dismiss} className="-mr-1.5" onClick={pending.dismiss}>
            <X className="size-4" />
          </IconButton>
        </div>
        {isCollapsed || !question.options.length ? null : (
          // biome-ignore lint/a11y/useSemanticElements: a fieldset can't have this layout
          <div
            role="group"
            aria-label={question.question}
            className="flex shrink-0 flex-col gap-1.5"
          >
            {question.options.map(({label, description, preview}, position) => {
              const isChosen = !answer.custom.trim() && answer.chosen.includes(label)
              return (
                <div
                  key={label}
                  className={`rounded-lg ring-1 transition-[background-color,box-shadow] ${isChosen ? 'bg-primary/4 ring-primary/60' : 'ring-zinc-950/10 hover:bg-muted hover:ring-zinc-950/20'}`}
                >
                  <button
                    type="button"
                    aria-pressed={isChosen}
                    onClick={() => choose(label)}
                    className="group/option flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left"
                  >
                    <OptionMark isChosen={isChosen} isSquare={question.multiSelect} />
                    <span className="flex min-w-0 flex-1 flex-col">
                      <span className="text-sm">{label}</span>
                      {description && description !== label ? (
                        <span className="text-xs text-pretty text-muted-foreground">
                          {description}
                        </span>
                      ) : null}
                    </span>
                    {position < MAX_SHORTCUTS ? <Kbd>{`⌥${position + 1}`}</Kbd> : null}
                  </button>
                  {preview ? (
                    <Markdown
                      text={preview}
                      className="px-3 pb-2.5 pl-10 text-xs text-foreground/70"
                    />
                  ) : null}
                </div>
              )
            })}
          </div>
        )}
      </section>
    </ContextMenu>
  )
}

function OptionMark({isChosen, isSquare}: {isChosen: boolean; isSquare: boolean}) {
  return (
    <span
      aria-hidden="true"
      className={`inline-flex size-4 shrink-0 items-center justify-center border ${isSquare ? 'rounded' : 'rounded-full'} ${isChosen ? 'border-primary bg-primary text-primary-foreground' : 'border-zinc-950/25 bg-card'}`}
    >
      {isChosen ? (
        isSquare ? (
          <Check className="size-3" strokeWidth={3} />
        ) : (
          <span className="size-1.5 rounded-full bg-primary-foreground" />
        )
      ) : null}
    </span>
  )
}
