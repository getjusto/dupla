import {usePreference} from '../lib/preference.ts'
import {ORDERS, type Order} from '../lib/results.ts'

/** How the person wants the files, in the list and going from one to the next. */
export function useFileOrder() {
  return usePreference<Order>('filesOrder', ORDERS)
}
