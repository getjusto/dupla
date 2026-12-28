import {FileImage, FileSpreadsheet, FileText, Upload} from 'lucide-react'
import type {ReactNode} from 'react'
import {addLine} from '../chat/composers.ts'
import {copy} from '../copy.ts'

const IDEAS: {icon: ReactNode; idea: (typeof copy.files.ideas)[number]}[] = [
  <FileImage key="image" className="size-4" />,
  <FileText key="text" className="size-4" />,
  <FileSpreadsheet key="table" className="size-4" />,
].flatMap((icon, index) => {
  const idea = copy.files.ideas[index]
  return idea ? [{icon, idea}] : []
})

/** Before there is any file: what goes here, and how to start. */
export function EmptyFiles({chatId, onAdd}: {chatId: string; onAdd: () => void}) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center overflow-y-auto px-6 pb-10">
      <div className="flex w-full max-w-xs flex-col gap-5">
        <div className="flex flex-col gap-1 text-center">
          <h2 className="text-base font-semibold text-balance">{copy.panel.noFilesTitle}</h2>
          <p className="text-sm text-pretty text-muted-foreground">{copy.panel.noFilesBody}</p>
        </div>
        <ul role="list" className="flex flex-col gap-1.5">
          {IDEAS.map(({icon, idea}) => (
            <li key={idea.title}>
              <button
                type="button"
                onClick={() => addLine(chatId, idea.prompt)}
                className="flex w-full items-center gap-3 rounded-xl border border-border p-3 text-left text-sm transition-[border-color,box-shadow] hover:border-zinc-950/20 hover:shadow-card"
              >
                <span className="text-primary">{icon}</span>
                {idea.title}
              </button>
            </li>
          ))}
        </ul>
        <button
          type="button"
          onClick={onAdd}
          className="flex items-center justify-center gap-2 rounded-xl border-2 border-dashed border-zinc-300 px-4 py-3.5 text-sm text-muted-foreground hover:border-primary/50 hover:text-foreground"
        >
          <Upload className="size-4 shrink-0" />
          {copy.files.dropHere}
        </button>
      </div>
    </div>
  )
}
