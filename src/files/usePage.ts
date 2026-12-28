import {useEffect, useState} from 'react'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {withOwnFiles} from './ownFiles.ts'

/** A page with the files of the project it uses. `null` until they are all in it. */
export function usePage(html: string | null, path: string): string | null {
  const {id} = useWorkspace()
  const [page, setPage] = useState<string | null>(null)
  useEffect(() => {
    if (html === null) return
    let isCurrent = true
    withOwnFiles(html, path, path => app.readFile(id, path)).then(
      page => isCurrent && setPage(page),
      () => isCurrent && setPage(html),
    )
    return () => {
      isCurrent = false
    }
  }, [id, html, path])
  return page
}
