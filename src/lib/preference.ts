/** Choices of the person about how something looks, kept for the next time. */
import {useEffect, useSyncExternalStore} from 'react'
import {app} from './app.ts'

const known = new Map<string, string>()
const listeners = new Set<() => void>()

function keep(name: string, value: string) {
  known.set(name, value)
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function setPreference(name: string, value: string) {
  if (known.get(name) === value) return
  keep(name, value)
  app.setPreference(name, value)
}

/** One of `values`. The first one until the person chooses. */
export function usePreference<Value extends string>(
  name: string,
  values: readonly [Value, ...Value[]],
): [Value, (value: Value) => void] {
  useEffect(() => {
    if (known.has(name)) return
    app.preference(name).then(stored => {
      if (stored !== null && !known.has(name)) keep(name, stored)
    })
  }, [name])
  const stored = useSyncExternalStore(subscribe, () => known.get(name))
  const choose = (value: Value) => setPreference(name, value)
  return [values.find(value => value === stored) ?? values[0], choose]
}
