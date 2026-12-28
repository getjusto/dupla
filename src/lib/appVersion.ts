import {useEffect, useState} from 'react'
import type {AppVersion} from '../types/index.ts'
import {app, onAppEvent} from './app.ts'

/** The version of the app and what it knows of the next one. `null` until it is read. */
export function useAppVersion(): AppVersion | null {
  const [version, setVersion] = useState<AppVersion | null>(null)
  useEffect(() => {
    const read = () => app.appVersion().then(setVersion)
    // The event says what changed, but only the app knows its version.
    const stop = onAppEvent(event => event.type === 'appUpdate' && read())
    read()
    return stop
  }, [])
  return version
}
