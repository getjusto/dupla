import {History, Undo2, X} from 'lucide-react'
import type {ReactNode} from 'react'
import {Button, IconButton} from '../components/Button.tsx'
import {Menu, MenuItem, MenuLabel} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {momentText} from '../lib/dates.ts'
import type {FileVersion} from '../types/index.ts'

/** How the file was before. Only when it has been in another way. */
export function VersionPicker({
  versions,
  current,
  onChoose,
}: {
  versions: FileVersion[]
  /** `null` is how it is now. */
  current: FileVersion | null
  onChoose: (version: FileVersion | null) => void
}) {
  if (!versions.length) return null
  return (
    <Menu
      align="end"
      trigger={
        <IconButton label={copy.versions.title} aria-pressed={current !== null}>
          <History className="size-4" />
        </IconButton>
      }
    >
      <MenuLabel>{copy.versions.title}</MenuLabel>
      <MenuItem checked={current === null} onSelect={() => onChoose(null)}>
        {copy.versions.now}
      </MenuItem>
      {versions.map(version => (
        <MenuItem
          key={version.id}
          checked={version.id === current?.id}
          onSelect={() => onChoose(version)}
        >
          {momentText(version.savedAt)}
        </MenuItem>
      ))}
    </Menu>
  )
}

/** Over a version: it says which one it is, and lets go back to it. */
export function VersionBar({
  version,
  onRestore,
  onLeave,
  children,
}: {
  version: FileVersion
  onRestore: () => void
  onLeave: () => void
  children?: ReactNode
}) {
  return (
    <div className="@container shrink-0 border-b border-border/70 bg-warning/10">
      <div className="flex min-h-11 flex-wrap items-center gap-x-2 gap-y-1 py-1.5 pr-2 pl-4 text-sm">
        <History aria-hidden="true" className="size-4 shrink-0 text-warning-foreground" />
        <p
          className="min-w-0 flex-1 truncate"
          title={copy.versions.shown(momentText(version.savedAt))}
        >
          {momentText(version.savedAt)}
        </p>
        {children}
        <Button icon={<Undo2 className="size-4" />} onClick={onRestore} className="order-1">
          {copy.versions.restore}
        </Button>
        <IconButton label={copy.versions.leave} onClick={onLeave} className="@sm:order-2">
          <X className="size-4" />
        </IconButton>
      </div>
    </div>
  )
}
