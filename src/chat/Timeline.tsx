import {ArrowDown, ArrowDownToLine, ChevronDown, ChevronRight, Copy, List, Play} from 'lucide-react'
import {
  memo,
  useContext,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import {Button} from '../components/Button.tsx'
import {CopyButton} from '../components/CopyButton.tsx'
import {FindBar, type FindBarHandle} from '../components/FindBar.tsx'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {momentText} from '../lib/dates.ts'
import {useFind} from '../lib/finding.ts'
import {clearHighlight, highlight} from '../lib/highlight.ts'
import {type Jump, jumpTo, useJump} from '../lib/jump.ts'
import {useLiveness} from '../lib/liveness.ts'
import {withFileNames} from '../lib/references.ts'
import {plain} from '../lib/search.ts'
import {AnswerItems, MessageItems} from '../menus/AnswerItems.tsx'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import type {ChatItem} from '../types/index.ts'
import {ApprovalCard} from './ApprovalCard.tsx'
import {ChatContext} from './chatContext.ts'
import {conversationText} from './conversation.ts'
import {LiveFiles} from './LiveFiles.tsx'
import {MadeFiles} from './MadeFiles.tsx'
import {Markdown} from './Markdown.tsx'
import {RemovedFiles} from './RemovedFiles.tsx'
import {SentMessage} from './SentMessage.tsx'
import {ShownData} from './ShownData.tsx'
import {TurnError, type WaysOut} from './TurnError.tsx'
import {type ItemOf, isOf, type Turn, toTurns} from './turns.ts'
import {ViewCard} from './ViewCard.tsx'
import {Thinking, WorkGroupRow, WorkRow} from './WorkRow.tsx'
import {groupWork} from './workGroups.ts'

/** The person reads the end if they are this close to it. */
const END_PX = 48
/** Drawn when a chat opens, and added each time the person goes up to where they end. */
const TURNS_PER_PAGE = 15
/** Before the person arrives at the first one that is drawn. */
const EARLIER_PX = 800

/** A message to look at, and what to mark in it. */
interface Revealed {
  itemId: string
  search: string
}

export function Timeline({
  chatId,
  items,
  isRunning,
  ways,
}: {
  chatId: string
  items: ChatItem[]
  isRunning: boolean
  ways: WaysOut
}) {
  const lastTurns = useRef<Turn[]>([])
  const turns = useMemo(() => {
    lastTurns.current = toTurns(items, lastTurns.current)
    return lastTurns.current
  }, [items])
  /** The first turn that is drawn. `null` until the chat is here. */
  const [from, setFrom] = useState<number | null>(null)
  if (from === null && turns.length) setFrom(Math.max(0, turns.length - TURNS_PER_PAGE))
  const drawn = turns.slice(from ?? 0)
  const scroller = useRef<HTMLDivElement>(null)
  /** Follows the answer while the person is at the end. */
  const [isAtEnd, setIsAtEnd] = useState(true)
  const [more, setMore] = useState({above: false, below: false})
  const content = useRef<HTMLDivElement>(null)
  const lastTop = useRef(0)
  /** How much there was before drawing earlier turns: what is read stays where it is. */
  const heightBefore = useRef<number | null>(null)
  const [revealed, setRevealed] = useState<Revealed | null>(null)

  useEffect(() => {
    const element = scroller.current
    if (!element || !content.current || !isAtEnd) return
    const follow = () => {
      element.scrollTop = element.scrollHeight
    }
    follow()
    const observer = new ResizeObserver(follow)
    observer.observe(content.current)
    // The message box grows, and leaves less space for this.
    observer.observe(element)
    return () => observer.disconnect()
  }, [isAtEnd])

  // biome-ignore lint/correctness/useExhaustiveDependencies: only after drawing earlier turns
  useLayoutEffect(() => {
    const element = scroller.current
    if (!element || heightBefore.current === null) return
    element.scrollTop += element.scrollHeight - heightBefore.current
    heightBefore.current = null
  }, [from])

  const reveal = (itemId: string, search: string) => {
    const index = turns.findIndex(turn => turn.items.some(({id}) => id === itemId))
    if (index < 0) return
    setIsAtEnd(false)
    setFrom(from => Math.min(from ?? index, Math.max(0, index - 1)))
    setRevealed({itemId, search})
  }

  useEffect(() => {
    if (!revealed) return
    // The steps where it is may be opening.
    const frame = requestAnimationFrame(() => {
      const element = content.current?.querySelector(`[data-item="${revealed.itemId}"]`)
      const view = scroller.current
      if (!element || !view) return
      const place = highlight(element, revealed.search) ?? element
      const top = place.getBoundingClientRect().top - view.getBoundingClientRect().top
      view.scrollTop += top - view.clientHeight / 3
    })
    return () => {
      cancelAnimationFrame(frame)
      clearHighlight()
    }
  }, [revealed])

  const jump = useJump(chatId)
  const arrive = useEffectEvent((jump: Jump) => {
    reveal(jump.itemId, jump.search)
    jumpTo(null)
  })
  const isJumpHere = jump !== null && items.some(({id}) => id === jump.itemId)
  useEffect(() => {
    if (jump && isJumpHere) arrive(jump)
  }, [jump, isJumpHere])

  const goToEnd = () => {
    setRevealed(null)
    scroller.current?.scrollTo({top: scroller.current.scrollHeight, behavior: 'smooth'})
  }

  return (
    <div className="relative min-h-0 flex-1">
      <Find items={items} onReveal={reveal} onLeave={() => setRevealed(null)} />
      <ContextMenu
        items={
          <>
            <MenuItem
              icon={<Copy className="size-4" />}
              onSelect={() => copyText(conversationText(items))}
            >
              {copy.menu.copyChat}
            </MenuItem>
            {isAtEnd ? null : (
              <MenuItem icon={<ArrowDownToLine className="size-4" />} onSelect={goToEnd}>
                {copy.chat.goToEnd}
              </MenuItem>
            )}
          </>
        }
      >
        <div
          ref={scroller}
          onScroll={({currentTarget: {scrollTop, scrollHeight, clientHeight}}) => {
            const rest = scrollHeight - scrollTop - clientHeight
            const isNear = rest < END_PX
            setMore({above: scrollTop > 1, below: rest > 1})
            // Only the person goes up: anything else that moves the end is followed.
            if (isNear) setIsAtEnd(true)
            else if (scrollTop < lastTop.current) setIsAtEnd(false)
            lastTop.current = scrollTop
            if (from && scrollTop < EARLIER_PX && !isAtEnd) {
              heightBefore.current = scrollHeight
              setFrom(Math.max(0, from - TURNS_PER_PAGE))
            }
          }}
          data-above={more.above || undefined}
          data-below={more.below || undefined}
          className="scroll-fade h-full overflow-y-auto"
        >
          <div
            ref={content}
            role="log"
            className="mx-auto flex w-full max-w-184 flex-col gap-10 px-5 pt-4 pb-10"
          >
            {drawn.map((turn, index) => {
              const isLast = index === drawn.length - 1
              const isRevealed = turn.work.some(({id}) => id === revealed?.itemId)
              return (
                <TurnView
                  key={turn.id}
                  turn={turn}
                  isRunning={isRunning && isLast}
                  isLast={isLast}
                  isRevealed={isRevealed}
                  ways={ways}
                />
              )
            })}
          </div>
        </div>
      </ContextMenu>
      {isAtEnd ? null : (
        <button
          type="button"
          title={copy.chat.goToEnd}
          aria-label={copy.chat.goToEnd}
          onClick={goToEnd}
          className="animate-rise absolute inset-x-0 bottom-3 mx-auto flex h-8 w-fit min-w-8 items-center justify-center gap-1.5 rounded-full bg-card px-2 text-sm shadow-popup ring-1 ring-zinc-950/10 hover:bg-accent"
        >
          {isRunning ? <span className="shimmer pl-1.5">{copy.sidebar.working}</span> : null}
          <ArrowDown className="size-4 text-muted-foreground" />
        </button>
      )}
    </div>
  )
}

/** Messages that have it, in order. */
function messagesWith(items: ChatItem[], search: string): string[] {
  const wanted = plain(search.trim())
  if (!wanted) return []
  return items
    .filter(
      item =>
        (isOf('user')(item) || isOf('assistant')(item)) &&
        plain(withFileNames(item.content.text)).includes(wanted),
    )
    .map(({id}) => id)
}

/** What ⌘F opens over the chat. It starts at the last message and goes back. */
function Find({
  items,
  onReveal,
  onLeave,
}: {
  items: ChatItem[]
  onReveal: (itemId: string, search: string) => void
  onLeave: () => void
}) {
  /** `null` while it is closed. */
  const [search, setSearch] = useState<string | null>(null)
  const [shown, setShown] = useState<string | null>(null)
  const bar = useRef<FindBarHandle>(null)
  useFind('chat', () => {
    if (search === null) setSearch('')
    else bar.current?.select()
  })
  const found = useMemo(() => messagesWith(items, search ?? ''), [items, search])
  if (search === null) return null
  const position = shown === null ? -1 : found.indexOf(shown)
  const show = (itemId: string | undefined, search: string) => {
    setShown(itemId ?? null)
    if (itemId) onReveal(itemId, search)
    else onLeave()
  }
  const step = (by: number) => show(found.at((Math.max(position, 0) + by) % found.length), search)
  return (
    <FindBar
      ref={bar}
      label={copy.find.inChat}
      search={search}
      result={found.length ? copy.find.position(position + 1, found.length) : copy.find.nothing}
      hasFound={found.length > 0}
      onSearch={search => {
        setSearch(search)
        show(messagesWith(items, search).at(-1), search)
      }}
      onBefore={() => step(-1)}
      onAfter={() => step(1)}
      onClose={() => {
        setSearch(null)
        show(undefined, '')
      }}
      className="animate-enter absolute top-1 right-4 z-10 w-80 max-w-[calc(100%-2rem)] rounded-xl bg-popover shadow-popup ring-1 ring-zinc-950/10"
    />
  )
}

const TurnView = memo(function TurnView({
  turn,
  isRunning,
  isLast,
  isRevealed,
  ways,
}: {
  turn: Turn
  isRunning: boolean
  isLast: boolean
  /** The person looks for one of its steps. */
  isRevealed: boolean
  ways: WaysOut
}) {
  /** `null` until the person opens or closes it: open while it works, or without an answer. */
  const [isOpenByPerson, setIsOpenByPerson] = useState<boolean | null>(null)
  const {isRetrying} = useLiveness(useContext(ChatContext).chatId)
  const isOpen = isRevealed || (isOpenByPerson ?? (isRunning || !turn.answer))
  const Chevron = isOpen ? ChevronDown : ChevronRight
  const work = isOpen ? turn.work : turn.summary
  /** What it answers, while it can still go on. */
  const message = (isLast && !isRunning && turn.message?.content.text) || null
  const hasError = turn.unsolved.some(isOf('error'))
  const isCut = turn.wasStopped || turn.milliseconds === null
  const isThinking = isRunning && (isRetrying || isIdle(turn))
  const toggleSteps = () => setIsOpenByPerson(!isOpen)
  return (
    <section className="flex flex-col gap-3">
      {turn.message ? <UserMessage item={turn.message} /> : null}
      {isRunning || turn.work.length || turn.milliseconds !== null ? (
        <div className="mt-1">
          {turn.work.length > turn.summary.length ? (
            <ContextMenu
              isPart
              items={
                <MenuItem icon={<List className="size-4" />} onSelect={toggleSteps}>
                  {isOpen ? copy.menu.hideSteps : copy.menu.showSteps}
                </MenuItem>
              }
            >
              <button
                type="button"
                aria-expanded={isOpen}
                onClick={toggleSteps}
                className="flex items-center gap-1 rounded-md px-1 text-sm leading-relaxed text-muted-foreground tabular-nums hover:text-foreground"
              >
                <WorkTime turn={turn} isRunning={isRunning} />
                <Chevron className="size-3.5 shrink-0" />
              </button>
            </ContextMenu>
          ) : (
            <p className="px-1 text-sm leading-relaxed text-muted-foreground tabular-nums">
              <WorkTime turn={turn} isRunning={isRunning} />
            </p>
          )}
        </div>
      ) : null}
      {work.length || isThinking ? (
        <div className="flex flex-col gap-0.5">
          {groupWork(work).map(row =>
            'items' in row ? (
              <WorkGroupRow key={row.id} group={row} />
            ) : (
              <WorkItem key={row.id} item={row} />
            ),
          )}
          {isThinking ? <Thinking since={turn.items.at(-1)?.createdAt ?? turn.startedAt} /> : null}
        </div>
      ) : null}
      {turn.unsolved.map(item => (
        <UnsolvedItem key={item.id} item={item} message={message} ways={ways} />
      ))}
      {turn.answer?.content.text ? <Answer item={turn.answer} isDone={!isRunning} /> : null}
      {isRunning ? <LiveFiles since={turn.startedAt} /> : null}
      {turn.files.length ? <MadeFiles files={turn.files} /> : null}
      {turn.removed.length ? <RemovedFiles paths={turn.removed} /> : null}
      {message !== null && isCut && !hasError ? (
        <Button
          icon={<Play className="size-3.5" />}
          onClick={() => ways.onResume(message)}
          className="mt-3 self-start"
        >
          {copy.common.continue}
        </Button>
      ) : null}
    </section>
  )
})

/** It can't go on without the person. */
function isWaiting({content}: ChatItem): boolean {
  return 'status' in content && content.status === 'waiting'
}

/** Nothing on the screen says what it does: it neither writes, uses a tool nor waits. */
function isIdle({work, unsolved, answer}: Turn): boolean {
  if (answer?.content.text) return false
  const isBusy = work.some(
    ({content}) => content.type === 'activity' && content.status === 'running',
  )
  return !isBusy && !unsolved.some(isWaiting)
}

const durations = {
  text(milliseconds: number): string {
    const seconds = Math.max(1, Math.round(milliseconds / 1000))
    if (seconds < 60) return `${seconds} s`
    const minutes = Math.floor(seconds / 60)
    if (minutes < 60) return `${minutes} min ${seconds % 60} s`
    return `${Math.floor(minutes / 60)} h ${minutes % 60} min`
  },
}

function WorkTime({turn, isRunning}: {turn: Turn; isRunning: boolean}) {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    if (!isRunning) return
    const timer = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [isRunning])
  if (isRunning && turn.unsolved.some(isWaiting)) return copy.chat.waitingForYou
  if (isRunning) return copy.chat.workingFor(durations.text(now - turn.startedAt))
  // The app closed in the middle: nobody knows how long it took.
  if (turn.wasInterrupted || turn.milliseconds === null) return copy.chat.interrupted
  const time = durations.text(turn.milliseconds)
  return turn.wasStopped ? copy.chat.stoppedAfter(time) : copy.chat.workedFor(time)
}

/** Something the assistant did, said or showed before its answer. */
function WorkItem({item}: {item: ChatItem}) {
  if (isOf('assistant')(item)) {
    return item.content.text ? (
      <ContextMenu isPart items={<AnswerItems text={item.content.text} />}>
        <div data-item={item.id} className="px-1 py-1.5">
          <Markdown text={item.content.text} className="text-sm" />
        </div>
      </ContextMenu>
    ) : null
  }
  if (isOf('user')(item)) {
    return (
      <div className="flex justify-end py-1.5">
        <UserMessage item={item} />
      </div>
    )
  }
  if (isOf('view')(item)) {
    const {view} = item.content
    return (
      <div className="my-1.25 flex flex-col">
        {view.kind === 'website' || view.kind === 'file' ? (
          <ViewCard view={view} />
        ) : (
          <ShownData id={item.id} view={view} />
        )}
      </div>
    )
  }
  return <WorkRow content={item.content} />
}

function UnsolvedItem({
  item: {id, content},
  message,
  ways,
}: {
  item: ChatItem
  message: string | null
  ways: WaysOut
}) {
  switch (content.type) {
    case 'approval':
      return <ApprovalCard itemId={id} approval={content} />
    case 'error':
      return <TurnError error={content.error} message={message} ways={ways} />
    // The question is on top of the message box.
    default:
      return null
  }
}

function UserMessage({item: {id, content, createdAt}}: {item: ItemOf<'user'>}) {
  return (
    <ContextMenu isPart items={<MessageItems text={content.text} />}>
      <div
        data-item={id}
        className="group relative flex max-w-[80%] flex-col items-end gap-1.5 self-end"
      >
        <SentMessage text={content.text} />
        <MessageActions side="right" moment={createdAt} text={content.text} />
      </div>
    </ContextMenu>
  )
}

function Answer({
  item: {id, content, createdAt},
  isDone,
}: {
  item: ItemOf<'assistant'>
  isDone: boolean
}) {
  return (
    <ContextMenu isPart items={<AnswerItems text={content.text} />}>
      <div data-item={id} className="group relative px-1">
        <Markdown text={content.text} className="text-sm" />
        {isDone ? <MessageActions side="left" moment={createdAt} text={content.text} /> : null}
      </div>
    </ContextMenu>
  )
}

/**
 * When it was said and a way to copy it, under the message while the pointer is over it. It uses
 * the space between messages, so it doesn't take any of its own.
 */
function MessageActions({
  side,
  moment,
  text,
}: {
  side: 'left' | 'right'
  moment: number
  text: string
}) {
  return (
    <div
      className={`absolute top-full flex items-center gap-1 pt-0.5 text-xs whitespace-nowrap text-muted-foreground tabular-nums opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 ${side === 'right' ? 'right-1 flex-row-reverse' : 'left-0'}`}
    >
      {text ? <CopyButton text={text} /> : null}
      <time dateTime={new Date(moment).toISOString()}>{momentText(moment)}</time>
    </div>
  )
}
