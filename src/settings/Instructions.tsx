import {useEffect, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useAction} from '../lib/useAction.ts'

/** Where the core keeps the notes for the assistant, in the workspace folder. */
const INSTRUCTIONS_FILE = 'instructions.md'
const SAVE_MS = 600

/** What the assistant always has to know. It is saved while it is written. */
export function Instructions({workspaceId}: {workspaceId: string}) {
  const {run: save, error} = useAction()
  const {run: load, error: loadError} = useAction()
  const [text, setText] = useState<string | null>(null)
  const [saved, setSaved] = useState('')

  useEffect(() => {
    load(async () => {
      const stored = await app.instructions(workspaceId)
      setText(stored)
      setSaved(stored)
    })
  }, [workspaceId, load])

  useEffect(() => {
    if (text === null || text === saved) return
    const keep = () =>
      save(async () => {
        await app.setInstructions(workspaceId, text)
        setSaved(text)
      })
    const timer = setTimeout(keep, SAVE_MS)
    return () => clearTimeout(timer)
  }, [workspaceId, text, saved, save])

  if (loadError) {
    return (
      <ErrorNotice
        error={loadError}
        action={
          <Button onClick={() => app.revealFile(workspaceId, INSTRUCTIONS_FILE)}>
            {copy.panel.reveal}
          </Button>
        }
      />
    )
  }
  if (text === null) return null
  return (
    <div className="flex flex-1 flex-col gap-3">
      <p className="text-sm text-pretty text-muted-foreground">{copy.settings.instructionsHelp}</p>
      <textarea
        name="instructions"
        aria-label={copy.settings.sections.instructions}
        placeholder={copy.settings.instructionsPlaceholder}
        value={text}
        maxLength={20_000}
        onChange={event => setText(event.target.value)}
        // Closing doesn't wait for the pause of who writes.
        onBlur={() => {
          if (text !== saved) app.setInstructions(workspaceId, text)
        }}
        className="min-h-48 flex-1 resize-none rounded-xl border border-zinc-950/10 bg-card px-4 py-3 text-sm leading-relaxed outline-none select-text placeholder:text-muted-foreground focus:border-zinc-950/25"
      />
      {error ? <ErrorNotice error={error} /> : null}
      <p role="status" className="text-xs text-muted-foreground">
        {text !== saved
          ? copy.settings.saving
          : text
            ? copy.settings.savedAlone
            : copy.settings.savesAlone}
      </p>
    </div>
  )
}
