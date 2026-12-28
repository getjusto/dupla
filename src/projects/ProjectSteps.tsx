import {Check, Circle} from 'lucide-react'
import {LinkButton} from '../components/Button.tsx'
import {Spinner} from '../components/Spinner.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import type {Project, ProjectSetup} from '../types/index.ts'

/** The order the app does them in. Authorizing is a part of connecting. */
const STEPS = ['preparing', 'installing', 'connecting'] as const

/** How connecting a project goes, a line for each step. */
export function ProjectSteps({
  project,
  setup,
  isRoomy = false,
}: {
  project: Project
  setup: ProjectSetup | null
  /** With the whole window for it. */
  isRoomy?: boolean
}) {
  const {provider, command} = project
  const program = command ?? provider
  const {preparing, installing, connecting} = copy.install.steps
  const isAuthorizing = setup?.kind === 'authorizing'
  const texts = {
    preparing,
    installing: {doing: installing.doing(program), done: installing.done(program)},
    connecting: {
      doing: isAuthorizing ? copy.install.authorizing(provider) : connecting.doing(provider),
      done: connecting.done(provider),
    },
  }
  const current = !setup
    ? STEPS.length
    : STEPS.indexOf(
        setup.kind === 'preparing' || setup.kind === 'installing' ? setup.kind : 'connecting',
      )
  return (
    <ol
      role="list"
      className={
        isRoomy ? 'divide-y divide-border/70 border-y border-border/70' : 'flex flex-col gap-3'
      }
      aria-live="polite"
    >
      {STEPS.map((step, index) => (
        <li key={step} className={`flex items-start gap-2.5 text-sm ${isRoomy ? 'py-3.5' : ''}`}>
          <span className="flex h-5 w-4 shrink-0 items-center justify-center">
            {index < current ? (
              <Check className="size-4 text-success-foreground" />
            ) : index === current ? (
              <Spinner className="size-4 text-primary" />
            ) : (
              <Circle className="size-2 text-zinc-300" />
            )}
          </span>
          <span className={index > current ? 'text-muted-foreground/70' : ''}>
            {index < current ? texts[step].done : texts[step].doing}
          </span>
          {step === 'connecting' && isAuthorizing ? (
            <LinkButton className="ml-auto shrink-0" onClick={() => app.openWeb(setup.page)}>
              {copy.install.openAgain}
            </LinkButton>
          ) : null}
        </li>
      ))}
    </ol>
  )
}
