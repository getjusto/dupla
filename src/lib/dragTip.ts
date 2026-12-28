import {useEffect, useState} from 'react'
import {app} from './app.ts'
import {setPreference, usePreference} from './preference.ts'

const NAME = 'dragTip'

/** The person already drags files, or doesn't want to be told. */
export function forgetDragTip() {
  setPreference(NAME, 'known')
}

/** Whether to tell the person that files can be dragged. */
export function useDragTip(): boolean {
  const [state] = usePreference(NAME, ['new', 'known'])
  /** Until it is read, nothing appears to go away at once. */
  const [isRead, setIsRead] = useState(false)
  useEffect(() => {
    app.preference(NAME).then(() => setIsRead(true))
  }, [])
  return isRead && state === 'new'
}
