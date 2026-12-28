import {useEffect, useState} from 'react'
import {app} from '../lib/app.ts'
import type {BrowserTab, Workspace} from '../types/index.ts'

export interface RecentPage {
  url: string
  title: string
}

const MAX_PAGES = 6

const preferenceOf = (workspaceId: string) => `recentPages:${workspaceId}`

function read(stored: string | null): RecentPage[] {
  try {
    const pages: unknown = JSON.parse(stored ?? '[]')
    return Array.isArray(pages) ? pages.filter(page => page?.url && page?.title) : []
  } catch {
    return []
  }
}

/** A sign-in page has another address each time, but only in what follows its path. */
function isSame(page: RecentPage, other: RecentPage) {
  const place = ({url}: RecentPage) => url.split(/[?#]/, 1)[0]
  return page.url === other.url || (page.title === other.title && place(page) === place(other))
}

/** Keeps the pages that finished loading, to go back to them from an empty tab. */
export function useRememberPages(workspaceId: string, tabs: BrowserTab[], workspace: Workspace) {
  const seen = tabs
    .filter(({url, title, isLoading, loadError}) => url && title && !isLoading && !loadError)
    // These already have a place of their own.
    .filter(({url}) => url !== workspace.adminUrl && url !== workspace.siteUrl)
    .map(({url, title}) => ({url: url ?? '', title: title ?? ''}))
  const key = JSON.stringify(seen)
  useEffect(() => {
    const pages: RecentPage[] = JSON.parse(key)
    if (!pages.length) return
    const name = preferenceOf(workspaceId)
    app.preference(name).then(stored => {
      const rest = read(stored).filter(old => !pages.some(page => isSame(page, old)))
      app.setPreference(name, JSON.stringify([...pages, ...rest].slice(0, MAX_PAGES)))
    })
  }, [workspaceId, key])
}

export interface RecentPages {
  pages: RecentPage[]
  forget: (url: string) => void
}

export function useRecentPages(workspaceId: string): RecentPages {
  const [pages, setPages] = useState<RecentPage[]>([])
  useEffect(() => {
    app.preference(preferenceOf(workspaceId)).then(stored => setPages(read(stored)))
  }, [workspaceId])
  const forget = (url: string) => {
    const rest = pages.filter(page => page.url !== url)
    setPages(rest)
    app.setPreference(preferenceOf(workspaceId), JSON.stringify(rest))
  }
  return {pages, forget}
}
