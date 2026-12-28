import {useCallback, useState} from 'react'
import type {AppError} from '../types/index.ts'
import {toAppError} from './app.ts'

/** Runs an operation and keeps whether it is running and how it failed. */
export function useAction() {
  const [isRunning, setIsRunning] = useState(false)
  const [error, setError] = useState<AppError | null>(null)

  const run = useCallback(async (operation: () => Promise<void>) => {
    setIsRunning(true)
    setError(null)
    try {
      await operation()
    } catch (failure) {
      setError(toAppError(failure))
    } finally {
      setIsRunning(false)
    }
  }, [])
  return {isRunning, error, run}
}
