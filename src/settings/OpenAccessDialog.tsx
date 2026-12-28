import {Button} from '../components/Button.tsx'
import {Dialog} from '../components/Dialog.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import type {OpenAccess} from '../types/index.ts'

/** An access this Mac forgot but whose end wasn't confirmed: the person can end it by hand. */
export function OpenAccessDialog({
  access: {name, url},
  onClose,
}: {
  access: OpenAccess
  onClose: () => void
}) {
  return (
    <Dialog
      title={copy.openAccess.title}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{copy.common.close}</Button>
          {url ? (
            <Button variant="primary" onClick={() => app.openWeb(url)}>
              {copy.openAccess.action(name)}
            </Button>
          ) : null}
        </>
      }
    >
      <p className="text-sm text-pretty text-muted-foreground">{copy.openAccess.body(name)}</p>
    </Dialog>
  )
}
