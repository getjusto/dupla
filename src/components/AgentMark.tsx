import type {AgentKind} from '../types/index.ts'

/** Initials, not logos: the makers' logos need their permission. */
const MARKS: Record<AgentKind, {text: string; colors: string}> = {
  codex: {text: 'Cx', colors: 'bg-emerald-100 text-emerald-800'},
  claude: {text: 'Cl', colors: 'bg-orange-100 text-orange-800'},
  claudeTerminal: {text: 'CC', colors: 'bg-orange-100 text-orange-800'},
}

export function AgentMark({agent}: {agent: AgentKind}) {
  const {text, colors} = MARKS[agent]
  return (
    <span
      aria-hidden="true"
      className={`inline-flex size-8 shrink-0 items-center justify-center rounded-lg text-xs font-semibold ${colors}`}
    >
      {text}
    </span>
  )
}
