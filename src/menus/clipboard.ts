import {copy} from '../copy.ts'
import {toAppError} from '../lib/app.ts'
import {notify} from '../lib/notices.ts'

/** Copies a text and tells it, because the menu that did it is gone. */
export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    notify({text: copy.chat.copied})
  } catch (error) {
    notify({text: copy.errors[toAppError(error).code], isError: true})
  }
}
