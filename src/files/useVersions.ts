import {useEffect, useState} from 'react'
import {app} from '../lib/app.ts'
import {useWorkspace} from '../lib/appState.ts'
import {isResult} from '../lib/results.ts'
import type {FileVersion} from '../types/index.ts'

const NONE: FileVersion[] = []

/** How a file was before, the last one first. They change with it. */
export function useVersions(path: string, modifiedAt: number | undefined): FileVersion[] {
  const {id} = useWorkspace()
  const [versions, setVersions] = useState(NONE)
  // biome-ignore lint/correctness/useExhaustiveDependencies: another change is another version
  useEffect(() => {
    if (!isResult(path)) return
    let isCurrent = true
    app.fileVersions(id, path).then(
      versions => isCurrent && setVersions(versions),
      error => console.error('Could not read the versions of a file', error),
    )
    return () => {
      isCurrent = false
    }
  }, [id, path, modifiedAt])
  return versions
}
