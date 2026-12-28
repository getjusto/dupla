import {Check, CircleAlert} from 'lucide-react'
import {type Notice, notify, useNotice} from '../lib/notices.ts'
import {Spinner} from './Spinner.tsx'

/** Where the notices are read: at the top of the card where the person is. */
export function NoticeArea({className = 'top-14'}: {className?: string}) {
  const notice = useNotice()
  return (
    <div
      role="status"
      className={`pointer-events-none absolute inset-x-4 z-30 flex justify-center ${className}`}
    >
      {notice ? <Bubble key={notice.text} notice={notice} /> : null}
    </div>
  )
}

function Bubble({notice: {text, isBusy, isError, action}}: {notice: Notice}) {
  return (
    <div className="animate-rise pointer-events-auto flex min-h-9 max-w-full items-center gap-2 rounded-xl bg-zinc-900 px-3 text-sm text-white shadow-popup">
      {isBusy ? (
        <Spinner className="size-4 text-white" />
      ) : isError ? (
        <CircleAlert className="size-4 shrink-0 text-red-400" />
      ) : (
        <Check className="size-4 shrink-0 text-emerald-400" />
      )}
      <span className="min-w-0 py-1.5 text-pretty">{text}</span>
      {action ? (
        <button
          type="button"
          onClick={() => {
            notify(null)
            action.run()
          }}
          className="-mr-2 h-7 shrink-0 rounded-lg px-2 font-medium hover:bg-white/15 focus-visible:outline-white"
        >
          {action.label}
        </button>
      ) : null}
    </div>
  )
}
