import {CircleAlert} from 'lucide-react'
import {Component, type ErrorInfo, type ReactNode} from 'react'
import {copy} from '../copy.ts'
import {Button} from './Button.tsx'

interface Props {
  children: ReactNode
  /** Something else to draw starts again without the error. */
  resetKey?: string | null | undefined
}

/** Something that can't be drawn doesn't take the rest of the window with it. */
export class ErrorBoundary extends Component<Props, {error: Error | null}> {
  override state: {error: Error | null} = {error: null}

  static getDerivedStateFromError(error: unknown) {
    return {error: error instanceof Error ? error : new Error(String(error))}
  }

  override componentDidCatch(error: Error, {componentStack}: ErrorInfo) {
    console.error('Could not draw a part of the window', error, componentStack)
  }

  override componentDidUpdate({resetKey}: Props) {
    if (this.state.error && resetKey !== this.props.resetKey) this.setState({error: null})
  }

  override render() {
    const {error} = this.state
    if (!error) return this.props.children
    return (
      <Trouble
        title={copy.trouble.part}
        detail={error.message}
        action={copy.common.retry}
        onAction={() => this.setState({error: null})}
      />
    )
  }
}

/** What went wrong where something should be, and what can be done. */
export function Trouble({
  title,
  body,
  detail,
  action,
  onAction,
}: {
  title: string
  body?: string
  /** For who can help. */
  detail: string
  action: string
  onAction: () => void
}) {
  return (
    <div
      role="alert"
      className="flex h-full flex-1 flex-col items-center justify-center gap-3 px-8 pb-10 text-center"
    >
      <CircleAlert className="size-5 text-muted-foreground" />
      <div className="flex max-w-[44ch] flex-col gap-1">
        <p className="text-sm font-medium text-balance">{title}</p>
        {body ? <p className="text-sm text-pretty text-muted-foreground">{body}</p> : null}
        {detail ? (
          <p className="selectable mt-1 font-mono text-xs wrap-anywhere text-muted-foreground">
            {detail}
          </p>
        ) : null}
      </div>
      <Button onClick={onAction}>{action}</Button>
    </div>
  )
}
