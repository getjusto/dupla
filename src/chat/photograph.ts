import {copy} from '../copy.ts'
import {readAddress} from '../lib/addresses.ts'
import {app} from '../lib/app.ts'
import type {Attachable} from '../lib/attachments.ts'

/** Enough to read the page. */
const PHOTO_WIDTH = 1600

/** What a page of the browser shows now, to add it to a message. */
export async function photograph(tabId: string, url: string): Promise<Attachable> {
  const photo = await app.photographTab(tabId, PHOTO_WIDTH)
  const name = copy.chat.photoName(readAddress(url).host)
  return {name, file: new File([photo], name, {type: 'image/jpeg'})}
}
