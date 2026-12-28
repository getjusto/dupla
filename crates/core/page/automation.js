// What the browser tools do inside a page. It runs in a world of its own: the page shares the
// document with it, but can't see or change this code. `playwright` finds elements and describes
// the page the way Playwright does, so an assistant can use the locators it already knows.
//
// Every function takes one object and answers a value that can be written as JSON. What goes wrong
// is `{error}`, in words for the assistant.
const automate = playwright => {
  const MAX_TEXT = 20_000
  const STABLE_LIMIT_MS = 600
  const MASK = '••••••••'
  const NOT_TEXT = [
    'button',
    'checkbox',
    'color',
    'file',
    'hidden',
    'image',
    'radio',
    'range',
    'reset',
    'submit',
  ]
  const VALUE_ONLY = ['color', 'date', 'datetime-local', 'month', 'range', 'time', 'week']
  const BUTTONS = {left: 0, middle: 1, right: 2}

  class Problem extends Error {}
  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

  /** References of the last snapshot. A new one, or another page, makes them old. */
  let generation = 0

  const find = ({locator, selector}) => {
    if (selector !== undefined) {
      try {
        return [...document.querySelectorAll(selector)]
      } catch {
        throw new Problem(
          '`selector` takes CSS; use `locator` for aria-ref=<ref>, role or text targets.',
        )
      }
    }
    const ref = /^\s*aria-ref\s*=\s*(\S+)\s*$/.exec(locator)?.[1]
    if (ref) {
      const [, taken, native] = /^m(\d+)-(e\d+)$/.exec(ref) ?? []
      const elements =
        Number(taken) === generation
          ? playwright.querySelectorAll(playwright.parseSelector(`aria-ref=${native}`), document)
          : []
      if (elements.length === 0)
        throw new Problem(
          'This element ref is stale. Navigation and new snapshots replace refs; take a fresh snapshot and use its refs.',
        )
      return elements
    }
    try {
      return playwright.querySelectorAll(playwright.parseSelector(locator), document)
    } catch {
      throw new Problem(
        'Invalid locator. Use aria-ref=<ref> from the latest snapshot or a Playwright role/text selector; put CSS in `selector`.',
      )
    }
  }

  /** Repeats `attempt` until it answers something, or fails with the last reason. */
  const until = async (deadline, attempt) => {
    let reason = 'No elements matched. Take a fresh snapshot and use its locator.'
    for (;;) {
      const result = await attempt(text => {
        reason = text
      })
      if (result !== undefined) return result
      if (Date.now() >= deadline) throw new Problem(`Timed out. ${reason}`)
      await sleep(80)
    }
  }

  const describe = element => playwright.previewNode(element)

  /** The only visible element of a target, ready to receive an action. */
  const ready = (target, deadline, states) =>
    until(deadline, async because => {
      const elements = find(target)
      const visible = elements.filter(
        element => playwright.elementState(element, 'visible', true).matches,
      )
      if (elements.length === 0) return undefined
      if (visible.length === 0) return because(`${describe(elements[0])} is not visible.`)
      if (visible.length > 1)
        return because(
          `${visible.length} elements matched, such as ${describe(visible[0])} and ${describe(visible[1])}. Use a more specific locator.`,
        )
      const [element] = visible
      for (const state of states)
        if (!playwright.elementState(element, state, true).matches)
          return because(`${describe(element)} is not ${state}.`)
      return element
    })

  /** Waits for an element to stop moving. A page nobody sees doesn't draw, so not for long. */
  const settle = element =>
    Promise.race([playwright.checkElementStates(element, ['stable'], true), sleep(STABLE_LIMIT_MS)])

  /** Where to point at an element so that it receives the event. */
  const pointAt = (element, deadline) =>
    until(deadline, async because => {
      element.scrollIntoView({block: 'center', inline: 'center', behavior: 'instant'})
      await settle(element)
      const box = [...element.getClientRects()].find(rect => rect.width > 0 && rect.height > 0)
      if (!box) return because(`${describe(element)} has no size.`)
      const clamp = (value, max) => Math.min(Math.max(value, 0), max - 1)
      const point = {
        x: clamp(box.x + box.width / 2, innerWidth),
        y: clamp(box.y + box.height / 2, innerHeight),
      }
      const hit = playwright.expectHitTarget(point, element)
      if (hit !== 'done') return because(`${hit.hitTargetDescription} covers ${describe(element)}.`)
      return point
    })

  const target = async (input, deadline, states = ['enabled']) => {
    if (input.x !== undefined) {
      const point = {x: input.x, y: input.y}
      return {point, element: document.elementFromPoint(point.x, point.y) ?? document.body}
    }
    const element = await ready(input, deadline, states)
    return {point: await pointAt(element, deadline), element}
  }

  /** An arrow that shows the person where the assistant is acting. */
  let pointer
  let pointerTimer
  const showPointer = ({x, y}) => {
    if (!pointer?.isConnected) {
      pointer = document.createElement('div')
      pointer.style.cssText =
        'all:initial;position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none;transition:transform 180ms ease-out,opacity 200ms'
      pointer.setAttribute('aria-hidden', 'true')
      const shadow = pointer.attachShadow({mode: 'closed'})
      shadow.innerHTML =
        '<svg width="22" height="22" viewBox="0 0 24 24" style="filter:drop-shadow(0 1px 2px rgb(0 0 0/.35))"><path d="M5 3l14 7.5-6.2 1.9L9.6 18z" fill="#18181b" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/></svg>'
      document.documentElement.append(pointer)
    }
    pointer.style.opacity = '1'
    pointer.style.transform = `translate(${x - 4}px,${y - 2}px)`
    clearTimeout(pointerTimer)
    pointerTimer = setTimeout(() => {
      pointer.style.opacity = '0'
    }, 2500)
  }

  const fire = (element, type, {point, button = 0, buttons = 0, detail = 0, ...rest}) => {
    const Kind = type.startsWith('pointer') ? PointerEvent : MouseEvent
    return element.dispatchEvent(
      new Kind(type, {
        bubbles: !type.endsWith('enter') && !type.endsWith('leave'),
        cancelable: true,
        composed: true,
        view: window,
        clientX: point.x,
        clientY: point.y,
        screenX: screenX + point.x,
        screenY: screenY + point.y,
        button,
        buttons,
        detail,
        ...(Kind === PointerEvent ? {pointerId: 1, pointerType: 'mouse', isPrimary: true} : {}),
        ...rest,
      }),
    )
  }

  /** Marks what is under the pointer, for the copies of the `:hover` rules. */
  const HOVER = 'data-dupla-hover'
  let hovered = []
  let hoverRules

  /** The rules of a style sheet that need the pointer, with the mark in its place. */
  const hoverRulesOf = rules =>
    [...rules].flatMap(rule => {
      if (rule.selectorText?.includes(':hover'))
        return `${rule.selectorText.replaceAll(':hover', `[${HOVER}]`)}{${rule.style.cssText}}`
      if (rule.cssRules && rule.conditionText !== undefined) {
        const inner = hoverRulesOf(rule.cssRules)
        return inner.length ? `@media ${rule.conditionText}{${inner.join('')}}` : []
      }
      return []
    })

  /**
   * A page only believes in a pointer while the window is active, and the person can be in another
   * app: its menus open with a copy of its own rules.
   */
  const hover = element => {
    for (const old of hovered) old.removeAttribute(HOVER)
    hovered = []
    for (let at = element; at; at = at.parentElement) {
      at.setAttribute(HOVER, '')
      hovered.push(at)
    }
    const rules = [...document.styleSheets].flatMap(sheet => {
      if (sheet.ownerNode === hoverRules) return []
      try {
        return hoverRulesOf(sheet.cssRules)
      } catch {
        // From another site: only its page can read it.
        return []
      }
    })
    hoverRules ??= document.createElement('style')
    if (!hoverRules.isConnected) document.head?.append(hoverRules)
    const text = rules.join('\n')
    if (hoverRules.textContent !== text) hoverRules.textContent = text
  }

  const moveTo = (element, point, buttons = 0) => {
    hover(element)
    for (const type of [
      'pointerover',
      'pointerenter',
      'mouseover',
      'mouseenter',
      'pointermove',
      'mousemove',
    ])
      fire(element, type, {point, buttons})
  }

  /** The part of the page at a point: what a real pointer would touch inside `element`. */
  const touched = (element, point) => {
    let at = document.elementFromPoint(point.x, point.y)
    while (at?.shadowRoot) {
      const inner = at.shadowRoot.elementFromPoint(point.x, point.y)
      if (!inner || inner === at) break
      at = inner
    }
    return at ?? element
  }

  const press = (element, point, button, detail) => {
    const down = {point, button, buttons: button === 2 ? 2 : button === 1 ? 4 : 1, detail}
    fire(element, 'pointerdown', {...down, detail: 0})
    if (fire(element, 'mousedown', down)) {
      const focusable = element.closest(
        'a[href],button,input,select,textarea,summary,[tabindex],[contenteditable=""],[contenteditable="true"]',
      )
      if (focusable) focusable.focus({preventScroll: true})
      else document.activeElement?.blur?.()
    }
    fire(element, 'pointerup', {point, button, detail: 0})
    fire(element, 'mouseup', {point, button, detail})
  }

  const actions = {
    async click(input, deadline) {
      const {point, element} = await target(input, deadline)
      const button = BUTTONS[input.button ?? 'left']
      showPointer(point)
      const at = touched(element, point)
      moveTo(at, point)
      // After the answer: a click can leave the page or open a dialog that stops it.
      setTimeout(() => {
        for (let count = 1; count <= (input.clickCount ?? 1); count++) {
          press(at, point, button, count)
          if (button === 0) fire(at, 'click', {point, detail: count})
          else fire(at, button === 2 ? 'contextmenu' : 'auxclick', {point, button, detail: count})
          if (count === 2 && button === 0) fire(at, 'dblclick', {point, detail: 2})
        }
      })
      return {}
    },

    async hover(input, deadline) {
      const {point, element} = await target(input, deadline, [])
      showPointer(point)
      moveTo(touched(element, point), point)
      // The window puts its own pointer there.
      return {point}
    },

    async drag(input, deadline) {
      const from = await ready({locator: input.source}, deadline, [])
      const to = await ready({locator: input.target}, deadline, [])
      const start = await pointAt(from, deadline)
      showPointer(start)
      const data = new DataTransfer()
      moveTo(from, start)
      fire(from, 'pointerdown', {point: start, buttons: 1})
      fire(from, 'mousedown', {point: start, buttons: 1, detail: 1})
      const isNative = from.closest('[draggable="true"]')
      const drag = (element, type, point) =>
        element.dispatchEvent(
          new DragEvent(type, {
            bubbles: true,
            cancelable: true,
            composed: true,
            clientX: point.x,
            clientY: point.y,
            dataTransfer: data,
          }),
        )
      if (isNative) drag(isNative, 'dragstart', start)
      const end = await pointAt(to, deadline)
      for (let step = 1; step <= 8; step++) {
        const point = {
          x: start.x + ((end.x - start.x) * step) / 8,
          y: start.y + ((end.y - start.y) * step) / 8,
        }
        const over = document.elementFromPoint(point.x, point.y) ?? to
        moveTo(over, point, 1)
        if (isNative) drag(over, 'dragover', point)
        showPointer(point)
        await sleep(20)
      }
      const over = touched(to, end)
      if (isNative) {
        drag(over, 'dragenter', end)
        drag(over, 'dragover', end)
        drag(over, 'drop', end)
        drag(isNative, 'dragend', end)
      }
      fire(over, 'pointerup', {point: end})
      fire(over, 'mouseup', {point: end, detail: 1})
      return {}
    },

    async type(input, deadline) {
      const named = input.locator !== undefined || input.selector !== undefined
      let element = named ? await ready(input, deadline, ['enabled']) : document.activeElement
      while (!named && element?.shadowRoot?.activeElement)
        element = element.shadowRoot.activeElement
      element = element?.closest?.('label')?.control ?? element
      const isField =
        element?.tagName === 'TEXTAREA' ||
        (element?.tagName === 'INPUT' && !NOT_TEXT.includes(element.type))
      const isValue = element?.tagName === 'INPUT' && VALUE_ONLY.includes(element.type)
      if (
        !(isField || isValue || element?.isContentEditable) ||
        element.readOnly ||
        element.disabled
      )
        throw new Problem('The target is not an enabled text field, so no text was typed.')
      if (named) showPointer(await pointAt(element, deadline))
      if (isValue) {
        playwright.fill(element, input.text)
        return {}
      }
      element.focus({preventScroll: true})
      if (input.clear) {
        playwright.selectText(element)
        if (input.text === '') document.execCommand('delete')
      } else if (named && isField) {
        const end = element.value.length
        // Some types, such as email, don't let the caret be moved.
        try {
          element.setSelectionRange(end, end)
        } catch {}
      }
      // As a person would, so editors and frameworks notice. One line at a time: Enter means
      // something else in many editors.
      if (input.text !== '') document.execCommand('insertText', false, input.text)
      return {}
    },

    async select(input, deadline) {
      const element = await ready(input, deadline, ['enabled'])
      const options = input.values.map(value => ({valueOrLabel: value}))
      const selected = await until(deadline, async because => {
        const result = playwright.selectOptions(element, options)
        return Array.isArray(result) ? result : because('The list has no such option.')
      })
      showPointer(await pointAt(element, deadline))
      return {selected}
    },

    async press(input) {
      const element = document.activeElement ?? document.body
      const modifiers = input.modifiers ?? []
      const {key} = input
      const held = {
        altKey: modifiers.includes('Alt'),
        ctrlKey: modifiers.includes('Control'),
        metaKey: modifiers.includes('Meta'),
        shiftKey: modifiers.includes('Shift'),
      }
      const event = {
        key,
        code: /^[a-z]$/i.test(key)
          ? `Key${key.toUpperCase()}`
          : /^\d$/.test(key)
            ? `Digit${key}`
            : key === ' '
              ? 'Space'
              : key,
        bubbles: true,
        cancelable: true,
        composed: true,
        ...held,
      }
      setTimeout(() => {
        const goesOn = element.dispatchEvent(new KeyboardEvent('keydown', event))
        if (goesOn && !held.metaKey && !held.ctrlKey && !held.altKey)
          defaultOf(element, key, held.shiftKey)
        element.dispatchEvent(new KeyboardEvent('keyup', event))
      })
      return {}
    },

    async scroll(input, deadline) {
      const named = input.locator !== undefined || input.selector !== undefined
      const by = {left: input.deltaX ?? 0, top: input.deltaY ?? 0, behavior: 'instant'}
      if (!named) {
        const moves = element =>
          element &&
          (element.scrollHeight > element.clientHeight || element.scrollWidth > element.clientWidth)
        const page = document.scrollingElement
        // Many apps scroll a part of the page, not the page.
        let inner = document.elementFromPoint(innerWidth / 2, innerHeight / 2)
        while (inner && !(moves(inner) && /auto|scroll/.test(getComputedStyle(inner).overflow)))
          inner = inner.parentElement
        const element = moves(page) ? page : (inner ?? page)
        element.scrollBy(by)
        return {}
      }
      ;(await ready(input, deadline, [])).scrollBy(by)
      return {}
    },

    async upload(input, deadline) {
      const element = await until(deadline, async because => {
        const [found] =
          input.locator === undefined && input.selector === undefined
            ? find({selector: 'input[type=file]'})
            : find(input)
        return found ?? because('There is no file field on the page.')
      })
      const field = element.closest('label')?.control ?? element
      const problem = playwright.setInputFiles(field, input.files)
      if (problem) throw new Problem(problem)
      return {}
    },
  }

  /** What a key does by itself, which an event made by a program doesn't. */
  const defaultOf = (element, key, isBack) => {
    const isText = element.isContentEditable || /^(INPUT|TEXTAREA)$/.test(element.tagName)
    if (key === 'Enter') {
      if (element.tagName === 'TEXTAREA' || element.isContentEditable)
        document.execCommand('insertLineBreak')
      else if (element.tagName === 'INPUT') {
        const submit = element.form?.querySelector('button:not([type]),[type=submit],[type=image]')
        if (submit) submit.click()
        else element.form?.requestSubmit()
      } else if (element.matches('a[href],button,summary')) element.click()
    } else if (
      key === ' ' &&
      element.matches('button,summary,input[type=checkbox],input[type=radio]')
    )
      element.click()
    else if (key === 'Backspace' && isText) document.execCommand('delete')
    else if (key === 'Delete' && isText) document.execCommand('forwardDelete')
    else if (key === 'Tab') {
      const all = [
        ...document.querySelectorAll(
          'a[href],button,input,select,textarea,summary,[tabindex]:not([tabindex="-1"]),[contenteditable="true"]',
        ),
      ].filter(other => !other.disabled && playwright.elementState(other, 'visible', true).matches)
      const next = all.indexOf(element) + (isBack ? -1 : 1)
      all[(next + all.length) % all.length]?.focus()
    } else if (key.length === 1 && isText) document.execCommand('insertText', false, key)
    else if (['PageDown', 'PageUp', 'Home', 'End'].includes(key) && !isText) {
      const page = document.scrollingElement
      const top = {
        PageDown: page.scrollTop + innerHeight * 0.9,
        PageUp: page.scrollTop - innerHeight * 0.9,
        Home: 0,
        End: page.scrollHeight,
      }
      page.scrollTo({top: top[key], behavior: 'instant'})
    }
  }

  /** Hides passwords and card data in what a snapshot answers. */
  const masker = () => {
    const secret = 'input[type=password],input[autocomplete^=cc-],input[autocomplete=one-time-code]'
    const values = [...document.querySelectorAll(secret)].map(field => field.value).filter(Boolean)
    values.sort((a, b) => b.length - a.length)
    return text => values.reduce((all, value) => all.replaceAll(value, MASK), text)
  }

  const api = {
    snapshot() {
      pointer?.remove()
      generation += 1
      const mask = masker()
      const tree = playwright
        .ariaSnapshot(document.body ?? document.documentElement, {mode: 'ai', boxes: true})
        .replaceAll(/\[ref=(e\d+)\]/g, `[ref=m${generation}-$1]`)
        .replaceAll(/data:[^,"\s]*,[^"\s)]*/g, 'data:')
      return {
        url: location.href.startsWith('data:') ? 'data:' : location.href,
        title: document.title,
        loading: document.readyState !== 'complete',
        visibleText: mask(document.body?.innerText ?? '').slice(0, MAX_TEXT),
        accessibilityTree: mask(tree).slice(0, MAX_TEXT),
        viewport: {width: innerWidth, height: innerHeight},
      }
    },

    act: ({action, ...input}) => actions[action](input, Date.now() + (input.timeoutMs ?? 15_000)),

    async waitFor({timeoutMs, text, urlIncludes, ...where}) {
      const named = where.locator !== undefined || where.selector !== undefined
      await until(Date.now() + (timeoutMs ?? 15_000), async because => {
        if (urlIncludes !== undefined && !location.href.includes(urlIncludes))
          return because(`The page is at ${location.href}.`)
        if (text !== undefined && !(document.body?.innerText ?? '').includes(text))
          return because('The text is not on the page.')
        if (
          named &&
          !find(where).some(element => playwright.elementState(element, 'visible', true).matches)
        )
          return because('No visible element matched.')
        return true
      })
      return {}
    },

    pageSize: () => ({width: innerWidth, height: innerHeight}),
  }

  globalThis.__dupla = {
    async run(name, input) {
      try {
        return await api[name](input)
      } catch (error) {
        return {
          error:
            error instanceof Problem
              ? error.message
              : `The page refused it: ${error?.message ?? error}`,
        }
      }
    },
  }
}
