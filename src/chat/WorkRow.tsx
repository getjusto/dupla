import {
  Brain,
  ChevronRight,
  Copy,
  Eye,
  FilePen,
  Globe,
  MessageCircleQuestion,
  MousePointerClick,
  Plug,
  Search,
  ShieldCheck,
  ShieldX,
  SquareTerminal,
  Store,
  Wrench,
} from 'lucide-react'
import {type ReactNode, useContext, useEffect, useState} from 'react'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {FileMenuItems} from '../files/FileMenu.tsx'
import {readAddress} from '../lib/addresses.ts'
import {fileName} from '../lib/files.ts'
import {useLiveness} from '../lib/liveness.ts'
import {withFileNames} from '../lib/references.ts'
import {useResults} from '../lib/resultsStore.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import type {Activity, ActivityStatus, ItemContent} from '../types/index.ts'
import {ChatContext} from './chatContext.ts'
import {Markdown} from './Markdown.tsx'
import {groupText, type WorkGroup} from './workGroups.ts'

interface Row {
  icon: ReactNode
  text: string
  /** What it acts on. */
  detail?: string | undefined
  status?: 'running' | 'failed' | undefined
  /** Said at the end, when it isn't what was expected. */
  note?: string | undefined
  /** Shown when the row opens. */
  body?: ReactNode
}

/** One thing the assistant did, in a line that opens to show the rest. */
export function WorkRow({content}: {content: ItemContent}) {
  const row = describe(content)
  if (!row) return null
  const {icon, text, detail, status, note, body} = row
  return (
    <ContextMenu isPart items={<WorkItems content={content} />}>
      <div>
        <Line icon={icon} isFailed={status === 'failed'} body={body}>
          <span
            className={`min-w-0 truncate text-muted-foreground ${status === 'running' ? 'shimmer' : ''}`}
          >
            {text}
            {detail ? <span className="text-foreground/80"> {detail}</span> : null}
          </span>
          {note ? <span className="shrink-0 text-muted-foreground">· {note}</span> : null}
        </Line>
      </div>
    </ContextMenu>
  )
}

/** What can be taken from a step: its file, or what was run and what came out. */
function WorkItems({content}: {content: ItemContent}) {
  const files = useResults()
  if (content.type !== 'activity') return <CopyStep content={content} />
  const {activity, output} = content
  if ('path' in activity && files?.some(({path}) => path === activity.path)) {
    return <FileMenuItems paths={[activity.path]} />
  }
  const result = output?.trim()
  return (
    <>
      {'command' in activity ? (
        <MenuItem
          icon={<SquareTerminal className="size-4" />}
          onSelect={() => copyText(activity.command)}
        >
          {copy.menu.copyCommand}
        </MenuItem>
      ) : (
        <CopyStep content={content} />
      )}
      {result ? (
        <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(result)}>
          {copy.menu.copyResult}
        </MenuItem>
      ) : null}
    </>
  )
}

/** As it is read in its row, or all of what the assistant thought. */
function CopyStep({content}: {content: ItemContent}) {
  const row = describe(content)
  const text =
    content.type === 'reasoning' ? content.text : [row?.text, row?.detail].filter(Boolean).join(' ')
  return (
    <MenuItem icon={<Copy className="size-4" />} onSelect={() => copyText(text)}>
      {copy.files.copy}
    </MenuItem>
  )
}

/** Several of the same in one line, which opens to show each one. */
export function WorkGroupRow({group}: {group: WorkGroup}) {
  const [first] = group.items
  if (!first) return null
  return (
    <Line
      icon={describeActivity(first.content.activity, 'completed').icon}
      list={group.items.map(item => <WorkRow key={item.id} content={item.content} />)}
    >
      <span className="min-w-0 truncate text-muted-foreground">{groupText(group)}</span>
    </Line>
  )
}

function Line({
  icon,
  isFailed = false,
  body,
  list,
  children,
}: {
  icon: ReactNode
  isFailed?: boolean
  body?: ReactNode
  /** Other lines under this one, instead of a body. */
  list?: ReactNode
  children: ReactNode
}) {
  const [isOpen, setIsOpen] = useState(false)
  const className =
    'flex min-h-6 w-full min-w-0 items-center gap-1.5 px-0.5 text-sm leading-relaxed'
  const line = (
    <>
      <span
        className={`flex size-6 shrink-0 items-center justify-center ${isFailed ? 'text-error' : 'text-muted-foreground'}`}
      >
        {icon}
      </span>
      {children}
    </>
  )
  if (!body && !list) return <div className={className}>{line}</div>
  return (
    <div className="group/row">
      <button
        type="button"
        aria-expanded={isOpen}
        onClick={() => setIsOpen(!isOpen)}
        className={`rounded-md text-left ${className}`}
      >
        {line}
        <ChevronRight
          className={`size-3 shrink-0 text-muted-foreground transition-transform ${isOpen ? 'rotate-90' : 'opacity-0 group-hover/row:opacity-100'}`}
        />
      </button>
      {!isOpen ? null : list ? (
        <div className="ml-3 border-l border-border pl-3">{list}</div>
      ) : (
        <div className="selectable my-1 ml-7.5 max-h-96 overflow-auto rounded-lg border border-border bg-muted px-2.5 py-2">
          {body}
        </div>
      )}
    </div>
  )
}

/** Silence longer than this isn't usual. */
const SLOW_MS = 2 * 60_000

/** Between one thing and the next. `since` is when it did the last one. */
export function Thinking({since}: {since: number}) {
  const {chatId} = useContext(ChatContext)
  const liveness = useLiveness(chatId)
  const [isSlow, setIsSlow] = useState(false)
  useEffect(() => {
    const look = () => setIsSlow(Date.now() - Math.max(since, liveness.heardAt) > SLOW_MS)
    look()
    const timer = setInterval(look, 5000)
    return () => clearInterval(timer)
  }, [since, liveness])
  const {retrying, slow, thinking} = copy.activity
  return (
    <p className="flex min-h-6 items-center gap-1.5 px-0.5 text-sm text-muted-foreground">
      <span className="flex size-6 shrink-0 items-center justify-center">
        <Brain className="size-4" />
      </span>
      <span className="shimmer">{liveness.isRetrying ? retrying : isSlow ? slow : thinking}</span>
    </p>
  )
}

function Output({text}: {text: string}) {
  return <pre className="font-mono text-xs leading-5 whitespace-pre-wrap wrap-anywhere">{text}</pre>
}

function describe(content: ItemContent): Row | null {
  switch (content.type) {
    case 'reasoning':
      return content.text.trim()
        ? {
            icon: <Brain className="size-4" />,
            text: copy.activity.thought,
            detail: firstLine(content.text),
            body: <Markdown text={content.text} className="text-sm text-muted-foreground" />,
          }
        : null
    case 'activity': {
      const {activity, status, output} = content
      const row = describeActivity(activity, status)
      return {
        ...row,
        icon: status === 'denied' ? <ShieldX className="size-4" /> : row.icon,
        status: status === 'completed' ? undefined : status === 'running' ? status : 'failed',
        note:
          status === 'denied'
            ? copy.activity.denied
            : status === 'failed'
              ? copy.activity.failed
              : undefined,
        body:
          activity.kind === 'command' || activity.kind === 'program' ? (
            <Output text={[`$ ${activity.command}`, output].filter(Boolean).join('\n\n')} />
          ) : output ? (
            <Output text={output} />
          ) : undefined,
      }
    }
    case 'approval':
      return {
        icon:
          content.status === 'approved' ? (
            <ShieldCheck className="size-4" />
          ) : (
            <ShieldX className="size-4" />
          ),
        text: copy.approval.outcome[content.status],
        detail: content.detail,
      }
    case 'question': {
      const answers = Object.values(content.answers).flatMap(answer => answer ?? [])
      return {
        icon: <MessageCircleQuestion className="size-4" />,
        text: copy.question.outcome[content.status],
        detail: withFileNames(answers.join(', ')) || content.questions[0]?.question,
        body: (
          <dl className="flex flex-col gap-2 text-sm">
            {content.questions.map(({id, question}) => (
              <div key={id}>
                <dt className="text-muted-foreground">{question}</dt>
                <dd>
                  {withFileNames(content.answers[id]?.join(', ') ?? '') || copy.question.noAnswer}
                </dd>
              </div>
            ))}
          </dl>
        ),
      }
    }
    default:
      return null
  }
}

function firstLine(text: string): string {
  return (
    text
      .trim()
      .split('\n')[0]
      ?.replaceAll(/[*_#`]/g, '')
      .trim() ?? ''
  )
}

/** In what tense it is said. */
const TENSES: Record<ActivityStatus, 'doing' | 'done' | 'tried'> = {
  running: 'doing',
  completed: 'done',
  failed: 'tried',
  denied: 'tried',
}

function describeActivity(activity: Activity, status: ActivityStatus): Row {
  const words = copy.activity[TENSES[status]]
  switch (activity.kind) {
    case 'command':
      return {
        icon: <SquareTerminal className="size-4" />,
        text: words.command,
        detail: activity.command,
      }
    case 'program':
      return {
        icon: activity.onlyReads ? <Store className="size-4" /> : <Wrench className="size-4" />,
        text: activity.onlyReads ? words.programRead : words.programWrite,
        detail: activity.provider,
      }
    case 'readFile':
      return {
        icon: <Eye className="size-4" />,
        text: words.readFile,
        detail: fileName(activity.path),
      }
    case 'writeFile':
      return {
        icon: <FilePen className="size-4" />,
        text: words.writeFile,
        detail: fileName(activity.path),
      }
    case 'searchFiles':
      return {
        icon: <Search className="size-4" />,
        text: words.searchFiles,
        detail: activity.query,
      }
    case 'searchWeb':
      return {
        icon: <Globe className="size-4" />,
        text: words.searchWeb,
        detail: activity.query,
      }
    case 'readPage':
      return {
        icon: <Globe className="size-4" />,
        text: words.readPage,
        detail: readAddress(activity.url).host,
      }
    case 'browser': {
      const texts: Record<string, string> = words.browser
      return {
        icon: ACTIONS_ON_A_PAGE.has(activity.tool) ? (
          <MousePointerClick className="size-4" />
        ) : (
          <Globe className="size-4" />
        ),
        text: texts[activity.tool] ?? words.browser.status,
        detail: activity.detail ?? undefined,
      }
    }
    case 'mcp':
      return {
        icon: <Plug className="size-4" />,
        text: words.mcp,
        detail: `${activity.server} · ${activity.tool}`,
      }
  }
}

const ACTIONS_ON_A_PAGE = new Set(['click', 'type', 'hover', 'select', 'drag', 'press', 'scroll'])
