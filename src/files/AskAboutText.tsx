import {MessageSquarePlus} from 'lucide-react'
import {type ReactNode, useContext, useEffect, useRef, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {AskAboutContext, shortText} from '../menus/askAbout.ts'

interface Chosen {
  text: string
  left: number
  top: number
}

/** What the person selects in `children` can be named in a message with a click. */
export function AskAboutText({children}: {children: ReactNode}) {
  const ask = useContext(AskAboutContext)
  const frame = useRef<HTMLDivElement>(null)
  const [chosen, setChosen] = useState<Chosen | null>(null)

  useEffect(() => {
    const read = () => {
      const selection = window.getSelection()
      const element = frame.current
      const text = shortText(selection?.toString() ?? '')
      const isHere = selection?.anchorNode && element?.contains(selection.anchorNode)
      if (!selection || !element || !text || !isHere || !selection.rangeCount) {
        setChosen(null)
        return
      }
      const place = selection.getRangeAt(0).getBoundingClientRect()
      const box = element.getBoundingClientRect()
      setChosen({
        text,
        left: Math.max(90, Math.min(box.width - 90, place.left + place.width / 2 - box.left)),
        // Over it, or under it when there is no space.
        top: place.top - box.top > 48 ? place.top - box.top - 40 : place.bottom - box.top + 8,
      })
    }
    // Once the person lets go: while they select, it would be in the way.
    const clear = () => window.getSelection()?.isCollapsed && setChosen(null)
    const release = (event: PointerEvent) => {
      // The other button opens a menu, which already has this.
      if (event.button === 0) read()
      else setChosen(null)
    }
    document.addEventListener('pointerup', release)
    document.addEventListener('keyup', read)
    document.addEventListener('selectionchange', clear)
    return () => {
      document.removeEventListener('pointerup', release)
      document.removeEventListener('keyup', read)
      document.removeEventListener('selectionchange', clear)
    }
  }, [])

  return (
    <div
      ref={frame}
      onScrollCapture={() => setChosen(null)}
      className="relative flex min-h-0 flex-1 flex-col"
    >
      {children}
      {ask && chosen ? (
        <div
          style={{left: chosen.left, top: chosen.top}}
          className="animate-rise absolute z-10 -translate-x-1/2"
        >
          <Button
            icon={<MessageSquarePlus className="size-4" />}
            // Pressing it doesn't lose what is selected.
            onPointerDown={event => event.preventDefault()}
            onClick={() => {
              ask.run(chosen.text)
              window.getSelection()?.removeAllRanges()
            }}
            className="shadow-popup"
          >
            {ask.label}
          </Button>
        </div>
      ) : null}
    </div>
  )
}
