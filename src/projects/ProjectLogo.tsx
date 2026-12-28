import {useState} from 'react'
import type {Workspace} from '../types/index.ts'

/** Without a logo, the initial on a color that always is the same for its name. */
const COLORS = [
  'bg-rose-100 text-rose-900',
  'bg-orange-100 text-orange-900',
  'bg-amber-100 text-amber-900',
  'bg-emerald-100 text-emerald-900',
  'bg-teal-100 text-teal-900',
  'bg-sky-100 text-sky-900',
  'bg-violet-100 text-violet-900',
  'bg-stone-200 text-stone-900',
]
export const SIZES = {
  tab: 'size-4 rounded text-[0.5625rem]',
  row: 'size-5 rounded-md text-2xs',
  menu: 'size-8 rounded-lg text-sm',
  card: 'h-14 min-w-14 max-w-32 rounded-xl text-xl',
}
/** Width by height from which a logo can't be read in a list. */
const TOO_WIDE = 2.4

export function ProjectLogo({
  name,
  logo,
  size = 'menu',
}: {
  name: string
  logo: Workspace['logo'] | undefined
  size?: keyof typeof SIZES
}) {
  const [wideLogo, setWideLogo] = useState<string | null>(null)
  if (logo && logo !== wideLogo) {
    return (
      <img
        src={logo}
        alt=""
        onLoad={({currentTarget: {naturalWidth, naturalHeight}}) => {
          if (size !== 'card' && naturalWidth > naturalHeight * TOO_WIDE) setWideLogo(logo)
        }}
        className={`${SIZES[size]} shrink-0 bg-white object-contain ring-1 ring-zinc-950/10`}
      />
    )
  }
  const sum = [...name].reduce((total, letter) => total + (letter.codePointAt(0) ?? 0), 0)
  return (
    <div
      aria-hidden="true"
      className={`${SIZES[size]} flex shrink-0 items-center justify-center font-semibold ${COLORS[sum % COLORS.length]}`}
    >
      {[...name.trim()][0]?.toLocaleUpperCase('es') ?? '·'}
    </div>
  )
}
