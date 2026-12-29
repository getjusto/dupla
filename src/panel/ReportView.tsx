import {ArrowDownRight, ArrowUpRight, Copy} from 'lucide-react'
import {useState} from 'react'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {copyText} from '../menus/clipboard.ts'
import {chartRow, DataItems} from '../menus/ViewItems.tsx'
import type {Chart, ChartPoint, View} from '../types/index.ts'
import {DataTable} from './tables.tsx'

type Report = Extract<View, {kind: 'report'}>

export function ReportView({
  metrics,
  chart,
  table,
  limit,
}: Pick<Report, 'metrics' | 'chart' | 'table'> & {
  /** Draws only the first rows of its table. */
  limit?: number | undefined
}) {
  return (
    <div className="flex flex-col gap-8">
      {metrics.length ? (
        <dl className="flex flex-wrap gap-2">
          {metrics.map(({label, value, change}) => (
            <ContextMenu
              key={label}
              isPart
              items={
                <MenuItem
                  icon={<Copy className="size-4" />}
                  detail={`${label}: ${value}`}
                  onSelect={() =>
                    copyText(`${label}: ${value}${change ? ` (${change.trim()})` : ''}`)
                  }
                >
                  {copy.files.copy}
                </MenuItem>
              }
            >
              <div className="flex min-w-0 flex-1 basis-40 flex-col rounded-xl border border-border px-4 py-3">
                <dt className="truncate text-sm text-muted-foreground">{label}</dt>
                <dd className="truncate text-xl font-semibold tracking-tight tabular-nums">
                  {value}
                </dd>
                {change ? <Change text={change} /> : null}
              </div>
            </ContextMenu>
          ))}
        </dl>
      ) : null}
      {chart ? <ChartFigure chart={chart} /> : null}
      {table ? <DataTable {...table} limit={limit} /> : null}
    </div>
  )
}

/** Up or down, without saying if that is good: for a cost it isn't. */
function Change({text}: {text: string}) {
  const trimmed = text.trim()
  const Arrow = /^\+/.test(trimmed) ? ArrowUpRight : /^[-−–]/.test(trimmed) ? ArrowDownRight : null
  return (
    <dd className="flex items-center gap-0.5 text-sm text-muted-foreground tabular-nums">
      {Arrow ? <Arrow aria-hidden="true" className="size-3.5" /> : null}
      {text}
    </dd>
  )
}

const WIDTH = 560
const HEIGHT = 200
/** Below the plot, for the names of the points. */
const AXIS = 24
/** Over the bars, for what each one is worth. */
const VALUES = 20
/** With more, their values run into each other. */
const MAX_VALUES = 8
const MAX_LABELS = 7

const compact = new Intl.NumberFormat('es', {notation: 'compact', maximumFractionDigits: 1})

function pointText({text, value}: ChartPoint): string {
  return text ?? value.toLocaleString('es')
}

/** The drawing of a chart. Without `onActive`, it doesn't react to the pointer. */
export function ChartPlot({
  chart: {title, kind, points},
  active = null,
  onActive,
}: {
  chart: Chart
  /** The point under the pointer. */
  active?: number | null
  onActive?: (index: number | null) => void
}) {
  const top = Math.max(...points.map(({value}) => value), 0)
  const bottom = Math.min(...points.map(({value}) => value), 0)
  const range = top - bottom || 1
  const showsValues = kind === 'bar' && bottom === 0 && points.length <= MAX_VALUES
  const room = showsValues ? VALUES : 4
  const y = (value: number) => ((top - value) / range) * (HEIGHT - room - 4) + room
  const best = points.findIndex(({value}) => value === top)
  const slot = WIDTH / points.length
  const center = (index: number) => slot * (index + 0.5)
  const labelEvery = Math.ceil(points.length / MAX_LABELS)
  return (
    <svg
      viewBox={`0 0 ${WIDTH} ${HEIGHT + AXIS}`}
      role="img"
      aria-label={title}
      onMouseLeave={() => onActive?.(null)}
      className="w-full"
    >
      {(showsValues ? [] : [top, bottom]).map((value, index) =>
        index === 1 && value === 0 ? null : (
          <text key={value} x={0} y={y(value) + 11} className="fill-muted-foreground text-[11px]">
            {compact.format(value)}
          </text>
        ),
      )}
      <line x1={0} x2={WIDTH} y1={y(0)} y2={y(0)} className="stroke-zinc-950/15" />
      {kind === 'line' ? (
        <polyline
          points={points.map(({value}, index) => `${center(index)},${y(value)}`).join(' ')}
          fill="none"
          strokeWidth={2}
          strokeLinejoin="round"
          strokeLinecap="round"
          className="stroke-primary"
        />
      ) : null}
      {points.map((point, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: two points can have the same label
        // biome-ignore lint/a11y/noStaticElementInteractions: only repeats the title of the point
        <g key={index} onMouseEnter={() => onActive?.(index)}>
          <title>{`${point.label}: ${pointText(point)}`}</title>
          {/* The whole slot reacts, not only the mark. */}
          <rect x={slot * index} width={slot} height={HEIGHT} fill="transparent" />
          {kind === 'bar' ? (
            <rect
              x={slot * index + Math.max(1, slot * 0.15)}
              width={Math.max(1, slot - 2 * Math.max(1, slot * 0.15))}
              y={Math.min(y(point.value), y(0))}
              height={Math.max(1, Math.abs(y(point.value) - y(0)))}
              rx={Math.min(5, slot / 6)}
              className={`transition-[fill] ${(active ?? best) === index ? 'fill-primary' : 'fill-primary/30'}`}
            />
          ) : active === index || points.length === 1 ? (
            <circle cx={center(index)} cy={y(point.value)} r={4} className="fill-primary" />
          ) : null}
          {showsValues ? (
            <text
              x={center(index)}
              y={y(point.value) - 6}
              textAnchor="middle"
              className={`text-[11px] tabular-nums ${(active ?? best) === index ? 'fill-foreground font-semibold' : 'fill-muted-foreground'}`}
            >
              {compact.format(point.value)}
            </text>
          ) : null}
          {index % labelEvery === 0 ? (
            <text
              x={center(index)}
              y={HEIGHT + 17}
              textAnchor="middle"
              className="fill-muted-foreground text-[11px]"
            >
              {point.label}
            </text>
          ) : null}
        </g>
      ))}
    </svg>
  )
}

function ChartFigure({chart}: {chart: Chart}) {
  const {title, points} = chart
  const [active, setActive] = useState<number | null>(null)
  const activePoint = active === null ? null : points[active]

  return (
    <ContextMenu
      items={
        <DataItems
          name={title}
          sheets={[{name: title, hasHead: false, rows: points.map(chartRow)}]}
        />
      }
    >
      <figure className="flex flex-col gap-2">
        <figcaption className="flex items-baseline justify-between gap-3 text-sm">
          <span className="font-medium">{title}</span>
          <span className="text-muted-foreground tabular-nums">
            {activePoint ? `${activePoint.label}: ${pointText(activePoint)}` : ''}
          </span>
        </figcaption>
        <ChartPlot chart={chart} active={active} onActive={setActive} />
      </figure>
    </ContextMenu>
  )
}
