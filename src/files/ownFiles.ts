/**
 * The files of the project that a page uses, put inside it. The page is shown closed, without a
 * way to ask for them.
 */
import {ATTACHMENTS, parentOf, RESULTS} from '../lib/references.ts'
import {MIME_TYPES} from './formats.ts'

type Read = (path: string) => Promise<ArrayBuffer>

const CSS_ADDRESS = /url\(\s*(['"]?)([^'")]+)\1\s*\)/g
const REMOTE = /^(https?:)?\/\//i

/** The path in the workspace of an address written in `page`. `null` when it leads elsewhere. */
function pathOf(address: string, page: string): string | null {
  if (/^[a-z][a-z\d+.-]*:/i.test(address) || /^[/#]/.test(address)) return null
  let path = address.replace(/[?#].*$/, '')
  try {
    path = decodeURIComponent(path)
  } catch {
    // It has a `%` of its own.
  }
  const steps: string[] = []
  for (const step of `${parentOf(page)}/${path}`.split('/')) {
    if (step === '..') steps.pop()
    else if (step && step !== '.') steps.push(step)
  }
  const [folder] = steps
  return folder === RESULTS || folder === ATTACHMENTS ? steps.join('/') : null
}

async function toDataUrl(bytes: ArrayBuffer, path: string): Promise<string> {
  const type = MIME_TYPES[path.split('.').at(-1)?.toLowerCase() ?? ''] ?? ''
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(new Blob([bytes], {type}))
  })
}

/** Whether it needs something from the internet, which isn't shown. */
export function usesInternet(html: string): boolean {
  const {images} = new DOMParser().parseFromString(html, 'text/html')
  return (
    [...images].some(image => REMOTE.test(image.getAttribute('src') ?? '')) ||
    [...html.matchAll(CSS_ADDRESS)].some(match => REMOTE.test(match[2] ?? ''))
  )
}

export async function withOwnFiles(html: string, page: string, read: Read): Promise<string> {
  const own = async (address: string, from: string): Promise<string | null> => {
    const path = pathOf(address, from)
    if (!path) return null
    // One that isn't there stays as it was written.
    const bytes = await read(path).catch(() => null)
    return bytes && toDataUrl(bytes, path)
  }
  const styles = async (css: string, from: string): Promise<string> => {
    let result = css
    for (const [whole, , address = ''] of css.matchAll(CSS_ADDRESS)) {
      const inside = await own(address, from)
      if (inside) result = result.replaceAll(whole, `url("${inside}")`)
    }
    return result
  }

  const document = new DOMParser().parseFromString(html, 'text/html')
  const work: Promise<unknown>[] = []
  for (const attribute of ['src', 'poster'] as const) {
    for (const element of document.querySelectorAll(`[${attribute}]`)) {
      const address = element.getAttribute(attribute) ?? ''
      work.push(
        own(address, page).then(inside => inside && element.setAttribute(attribute, inside)),
      )
    }
  }
  for (const element of document.querySelectorAll('[style*="url("]')) {
    const css = element.getAttribute('style') ?? ''
    work.push(styles(css, page).then(css => element.setAttribute('style', css)))
  }
  for (const element of document.querySelectorAll('style')) {
    work.push(
      styles(element.textContent ?? '', page).then(css => {
        element.textContent = css
      }),
    )
  }
  for (const link of document.querySelectorAll('link[rel~="stylesheet"]')) {
    const path = pathOf(link.getAttribute('href') ?? '', page)
    if (!path) continue
    work.push(
      read(path)
        .then(bytes => styles(new TextDecoder().decode(bytes), path))
        .then(css => {
          const style = document.createElement('style')
          style.textContent = css
          link.replaceWith(style)
        })
        .catch(() => {}),
    )
  }
  await Promise.all(work)
  return `<!doctype html>${document.documentElement.outerHTML}`
}
