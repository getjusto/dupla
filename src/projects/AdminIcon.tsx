import {LayoutDashboard} from 'lucide-react'
import {SIZES} from './ProjectLogo.tsx'

/** Where the project is managed, apart from its own site, which has its logo. */
export function AdminIcon({size = 'menu'}: {size?: 'tab' | 'row' | 'menu'}) {
  return (
    <span
      aria-hidden="true"
      className={`${SIZES[size]} flex shrink-0 items-center justify-center bg-zinc-900 text-white`}
    >
      <LayoutDashboard className="size-1/2" />
    </span>
  )
}
