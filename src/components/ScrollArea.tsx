import {type ComponentProps, useEffect, useRef, useState} from 'react'

/** A list that scrolls and fades where there is more to see. */
export function ScrollArea({className = '', children, ...props}: ComponentProps<'div'>) {
  const scroller = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const [more, setMore] = useState({above: false, below: false})

  useEffect(() => {
    const element = scroller.current
    if (!element || !content.current) return
    const measure = () => {
      const {scrollTop, scrollHeight, clientHeight} = element
      const above = scrollTop > 1
      const below = scrollHeight - clientHeight - scrollTop > 1
      setMore(known => (known.above === above && known.below === below ? known : {above, below}))
    }
    measure()
    element.addEventListener('scroll', measure, {passive: true})
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    observer.observe(content.current)
    return () => {
      element.removeEventListener('scroll', measure)
      observer.disconnect()
    }
  }, [])

  return (
    <div
      ref={scroller}
      data-above={more.above || undefined}
      data-below={more.below || undefined}
      className={`scroll-fade min-h-0 overflow-y-auto ${className}`}
      {...props}
    >
      <div ref={content}>{children}</div>
    </div>
  )
}
