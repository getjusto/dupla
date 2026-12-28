import {useEffect, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {Dialog} from '../components/Dialog.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {momentText} from '../lib/dates.ts'

/** The core leaves here the moment of the copy it had to use (`app.rs`). */
const PREFERENCE = 'recoveredCopy'

/** Tells once that the data is a copy of before. */
export function RecoveredNotice() {
  const [moment, setMoment] = useState<number | null>(null)
  useEffect(() => {
    app.preference(PREFERENCE).then(stored => setMoment(Number(stored) || null))
  }, [])
  if (moment === null) return null
  const close = () => {
    setMoment(null)
    app.setPreference(PREFERENCE, '')
  }
  return (
    <Dialog
      title={copy.trouble.recoveredTitle}
      onClose={close}
      footer={
        <Button variant="primary" onClick={close}>
          {copy.common.gotIt}
        </Button>
      }
    >
      <p className="text-sm text-pretty text-muted-foreground">
        {copy.trouble.recoveredBody(momentText(moment))}
      </p>
    </Dialog>
  )
}
