import {DropdownMenu, Slot} from 'radix-ui'
import {
  createContext,
  type MouseEvent,
  type ReactElement,
  type ReactNode,
  useCallback,
  useContext,
  useRef,
  useState,
} from 'react'
import {createPortal} from 'react-dom'
import {MENU, MenuSeparator} from '../components/Menu.tsx'
import {reachesPage, useCoverBrowser} from '../panel/coverBrowser.ts'
import {FieldItems} from './FieldItems.tsx'
import {type MenuPlace, type Point, readPlace, type SelectedText, withCorrections} from './place.ts'
import {SelectedTextItems} from './SelectedTextItems.tsx'

/** The actions of a menu, which can depend on what is under the pointer. `null` if there are none. */
export type MenuItems = ReactNode | ((place: MenuPlace) => ReactNode)

/** The actions of what is around a part of something. */
const AroundItems = createContext<(place: MenuPlace) => ReactNode>(() => null)

/**
 * What the right button opens over `children`. The innermost one with something to offer answers.
 * Text fields and selected text have the same actions everywhere, before the ones of `items`.
 */
export function ContextMenu({
  items,
  fieldItems = null,
  partItems = items,
  isPart = false,
  onChoose,
  children,
}: {
  items: MenuItems
  /** After the actions of a text field that is inside. */
  fieldItems?: ReactNode
  /** What its parts show of these, if it isn't everything. */
  partItems?: MenuItems
  /** It is inside something with a menu of its own, whose actions go after these. */
  isPart?: boolean
  /** Something of the menu was chosen, before it is done. */
  onChoose?: () => void
  children: ReactElement
}) {
  const [place, setPlace] = useState<MenuPlace | null>(null)
  const around = useContext(AroundItems)
  const read = (items: MenuItems, place: MenuPlace): ReactNode => {
    const own = typeof items === 'function' ? items(place) : items
    return isPart ? joined([own, around(place)]) : own
  }
  const itemsAt = (place: MenuPlace) => read(items, place)
  /** What is inside doesn't draw again when these change. */
  const latest = useRef(itemsAt)
  latest.current = place => read(partItems, place)
  const given = useCallback((place: MenuPlace) => latest.current(place), [])

  const open = async (event: MouseEvent<HTMLElement>) => {
    // Something inside already answered.
    if (event.defaultPrevented) return
    const {currentTarget: frame, clientX: x, clientY: y} = event
    const target = event.target as Element
    const place = readPlace(target, frame, {x, y})
    // A dialog that opened from here comes through here, and isn't here.
    const hasOwn = frame.contains(target) && itemsAt(place)
    if (!place.field && !place.selected && !hasOwn) return
    event.preventDefault()
    setPlace(place.field ? {...place, field: await withCorrections(place.field)} : place)
  }

  return (
    <>
      <AroundItems value={given}>
        <Slot.Root onContextMenu={open} {...(place && {'data-state': 'open'})}>
          {children}
        </Slot.Root>
      </AroundItems>
      {place ? (
        <OpenMenu
          key={`${place.x} ${place.y}`}
          place={place}
          selected={place.selected}
          onReturn={place.field?.resume}
          onChoose={onChoose}
          onClose={() => setPlace(null)}
        >
          {place.field
            ? joined([<FieldItems key="field" place={place.field} />, fieldItems])
            : joined([
                place.selected && <SelectedTextItems key="text" text={place.selected.text} />,
                itemsAt(place),
              ])}
        </OpenMenu>
      ) : null}
    </>
  )
}

/** The groups that have something, with a line between them. `null` if none does. */
function joined([first, second]: [ReactNode, ReactNode]): ReactNode {
  if (!first || !second) return first || second || null
  return (
    <>
      {first}
      <MenuSeparator />
      {second}
    </>
  )
}

const AfterMenu = createContext<(run: () => void) => void>(run => run())

/** Does something once the menu is gone and the keyboard is where it was. */
export function useAfterMenu(): (run: () => void) => void {
  return useContext(AfterMenu)
}

/** The button that opened the menu is let go sooner than this, unless the person drags to an item. */
const RELEASE_MS = 400

/** A menu in a point of the window. */
export function OpenMenu({
  place: {x, y},
  selected = null,
  onReturn,
  onChoose,
  onClose,
  children,
}: {
  place: Point
  /** Stays selected while the menu is open and after it. */
  selected?: SelectedText | null
  /** Gives the keyboard back. Without it, it goes to what had it. */
  onReturn?: (() => void) | undefined
  onChoose?: (() => void) | undefined
  onClose: () => void
  children: ReactNode
}) {
  useCoverBrowser(reachesPage(x))
  const [before] = useState(() => document.activeElement)
  const [openedAt] = useState(() => performance.now())
  const isPressed = useRef(false)
  const after = useRef<(() => void) | null>(null)
  const later = useCallback((run: () => void) => {
    after.current = run
  }, [])
  return (
    <DropdownMenu.Root open onOpenChange={isOpen => !isOpen && onClose()}>
      {createPortal(
        <DropdownMenu.Trigger asChild>
          <span aria-hidden="true" style={{position: 'fixed', left: x, top: y}} />
        </DropdownMenu.Trigger>,
        document.body,
      )}
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          side="right"
          align="start"
          sideOffset={2}
          collisionPadding={8}
          onPointerDownCapture={() => {
            isPressed.current = true
          }}
          // The pointer can move a little before it is let go: that doesn't choose what is under it.
          onPointerUpCapture={event => {
            const isRelease = !isPressed.current && performance.now() - openedAt < RELEASE_MS
            if (isRelease) event.stopPropagation()
          }}
          onClick={onChoose}
          onFocus={selected?.selectAgain}
          onCloseAutoFocus={event => {
            event.preventDefault()
            // What was chosen can have taken it somewhere else.
            const isFree = !document.activeElement || document.activeElement === document.body
            if (isFree && onReturn) onReturn()
            else if (isFree && before instanceof HTMLElement) before.focus({preventScroll: true})
            selected?.selectAgain()
            after.current?.()
          }}
          className={`max-h-(--radix-dropdown-menu-content-available-height) origin-top-left ${MENU}`}
        >
          <AfterMenu value={later}>{children}</AfterMenu>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  )
}
