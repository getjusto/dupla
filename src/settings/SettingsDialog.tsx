import {Bot, NotebookPen, Plug, Trash2, X} from 'lucide-react'
import {Dialog as RadixDialog} from 'radix-ui'
import type {ReactNode} from 'react'
import {IconButton} from '../components/Button.tsx'
import {CONTENT, OVERLAY} from '../components/Dialog.tsx'
import {ignoreWindowBar} from '../components/WindowBar.tsx'
import {copy} from '../copy.ts'
import {useApp} from '../lib/appState.ts'
import {useCoverBrowser} from '../panel/coverBrowser.ts'
import {ProjectLogo} from '../projects/ProjectLogo.tsx'
import type {Workspace} from '../types/index.ts'
import {AgentSettings} from './AgentSettings.tsx'
import {AppVersion} from './AppVersion.tsx'
import {DeletedChats} from './DeletedChats.tsx'
import {Instructions} from './Instructions.tsx'
import {ProjectSettings} from './ProjectSettings.tsx'

export type SettingsSection = 'assistants' | 'project' | 'instructions' | 'deleted'

/** What can be set: at the left the parts, for the whole app and for the project. */
export function SettingsDialog({
  section,
  onSection,
  onClose,
}: {
  section: SettingsSection
  onSection: (section: SettingsSection) => void
  onClose: () => void
}) {
  useCoverBrowser()
  const {workspace} = useApp()
  const tab = (id: SettingsSection, icon: ReactNode) => (
    <button
      key={id}
      type="button"
      role="tab"
      aria-selected={id === section}
      onClick={() => onSection(id)}
      className="flex h-8 items-center gap-2.5 rounded-lg px-2.5 text-left text-sm text-foreground/80 hover:bg-zinc-950/4 aria-selected:bg-card aria-selected:text-foreground aria-selected:shadow-card"
    >
      <span className="text-muted-foreground">{icon}</span>
      <span className="truncate">{copy.settings.sections[id]}</span>
    </button>
  )
  return (
    <RadixDialog.Root open onOpenChange={open => !open && onClose()}>
      <RadixDialog.Portal>
        <RadixDialog.Overlay className={OVERLAY} />
        <RadixDialog.Content
          aria-describedby={undefined}
          onInteractOutside={ignoreWindowBar}
          className={`${CONTENT} h-136 max-w-3xl flex-row! overflow-hidden`}
        >
          <div className="flex w-52 shrink-0 flex-col gap-4 bg-canvas p-3">
            <RadixDialog.Title className="px-2.5 pt-2 text-base font-semibold">
              {copy.settings.title}
            </RadixDialog.Title>
            <div role="tablist" aria-orientation="vertical" className="flex flex-col gap-px">
              {tab('assistants', <Bot className="size-4" />)}
              {workspace ? (
                <>
                  <ProjectName workspace={workspace} />
                  {tab('project', <Plug className="size-4" />)}
                  {tab('instructions', <NotebookPen className="size-4" />)}
                  {tab('deleted', <Trash2 className="size-4" />)}
                </>
              ) : null}
            </div>
            <div className="mt-auto">
              <AppVersion />
            </div>
          </div>
          <div role="tabpanel" className="flex min-w-0 flex-1 flex-col overflow-y-auto">
            <div className="sticky top-0 z-10 flex items-center justify-between bg-white pt-4 pr-4 pb-3 pl-6">
              <h2 className="text-base font-semibold">{copy.settings.sections[section]}</h2>
              <RadixDialog.Close asChild>
                <IconButton label={copy.common.close}>
                  <X className="size-4" />
                </IconButton>
              </RadixDialog.Close>
            </div>
            <div className="flex flex-1 flex-col px-6 pt-1 pb-6">
              {section === 'assistants' || !workspace ? (
                <AgentSettings />
              ) : section === 'project' ? (
                <ProjectSettings key={workspace.id} workspace={workspace} onRemoved={onClose} />
              ) : section === 'deleted' ? (
                <DeletedChats key={workspace.id} workspaceId={workspace.id} />
              ) : (
                <Instructions key={workspace.id} workspaceId={workspace.id} />
              )}
            </div>
          </div>
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  )
}

/** What is under it is only for this project. */
function ProjectName({workspace: {name, logo}}: {workspace: Workspace}) {
  return (
    <p className="flex items-center gap-2 px-2.5 pt-4 pb-1.5 text-xs font-medium text-muted-foreground">
      <ProjectLogo name={name} logo={logo} size="tab" />
      <span className="truncate">{name}</span>
    </p>
  )
}
