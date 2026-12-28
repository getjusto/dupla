import {Check, Copy} from 'lucide-react'
import {useState} from 'react'
import {copy} from '../copy.ts'
import {IconButton} from './Button.tsx'

const CONFIRM_MS = 1500

/** Copies a text and says for a moment that it did. */
export function CopyButton({text, className = ''}: {text: string; className?: string}) {
  const [isCopied, setIsCopied] = useState(false)
  return (
    <IconButton
      label={isCopied ? copy.chat.copied : copy.chat.copyMessage}
      onClick={async () => {
        await navigator.clipboard.writeText(text)
        setIsCopied(true)
        setTimeout(() => setIsCopied(false), CONFIRM_MS)
      }}
      className={`size-6 ${className}`}
    >
      {isCopied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
    </IconButton>
  )
}
