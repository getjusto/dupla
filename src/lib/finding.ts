/**
 * Who answers ⌘F. The chat, the files, a table and a page can all look for something, and they are
 * on the screen together: only the one the person used last does it.
 */
import {useEffect, useEffectEvent} from 'react'
import {type MenuAction, onMenuAction} from './menu.ts'

export type FindPlace = 'chat' | 'panel'

/** In the element that holds each place. */
export const PLACE = 'data-find-place'

const finders: {place: FindPlace; find: () => void}[] = []
let lastPlace: FindPlace = 'chat'

function remember(event: Event) {
  const place = event.target instanceof Element ? event.target.closest(`[${PLACE}]`) : null
  if (place) lastPlace = place.getAttribute(PLACE) as FindPlace
}

document.addEventListener('pointerdown', remember, true)
document.addEventListener('focusin', remember, true)

const ACTIONS: MenuAction[] = ['find', 'findInPage']
onMenuAction(action => {
  if (!ACTIONS.includes(action)) return
  // A page has the keyboard: what happens in it isn't heard here.
  const place = action === 'findInPage' ? 'panel' : lastPlace
  const finder = finders.findLast(finder => finder.place === place) ?? finders.at(-1)
  finder?.find()
})

/** Answers ⌘F while the component is on the screen, unless another one closer does it. */
export function useFind(place: FindPlace, find: () => void) {
  const run = useEffectEvent(find)
  useEffect(() => {
    const finder = {place, find: () => run()}
    finders.push(finder)
    return () => {
      finders.splice(finders.indexOf(finder), 1)
    }
  }, [place])
}
