import {useCallback, useEffect, useRef, useState} from 'react'

/**
 * Draws only the first `step` things of a long list, and as many more each time the person gets
 * near the end. `more` goes in an element after the last one. Other `items` start again.
 */
export function useGrowing(items: unknown, count: number, step: number) {
  const [shown, setShown] = useState(step)
  // biome-ignore lint/correctness/useExhaustiveDependencies: see above
  useEffect(() => setShown(step), [items, step])
  const observer = useRef<IntersectionObserver | null>(null)
  const more = useCallback(
    (end: HTMLElement | null) => {
      observer.current?.disconnect()
      if (!end) return
      observer.current = new IntersectionObserver(
        ([entry]) => entry?.isIntersecting && setShown(known => Math.min(known + step, count)),
        {rootMargin: '600px'},
      )
      observer.current.observe(end)
    },
    [count, step],
  )
  return {shown, more}
}
