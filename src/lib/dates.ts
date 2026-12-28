import {copy} from '../copy.ts'

const time = new Intl.DateTimeFormat('es', {hour: 'numeric', minute: '2-digit'})
const day = new Intl.DateTimeFormat('es', {day: 'numeric', month: 'short'})

/** The time, with the day when it wasn't today. */
export function momentText(moment: number): string {
  const date = new Date(moment)
  const isToday = date.toDateString() === new Date().toDateString()
  return isToday ? time.format(date) : `${day.format(date)}, ${time.format(date)}`
}

const DAY = 24 * 60 * 60_000

/** A moment that is about to come, inside a sentence: «a las 15:00», «mañana a las 9:00». */
export function comingText(moment: number): string {
  const date = new Date(moment)
  const isOn = (other: number) => date.toDateString() === new Date(other).toDateString()
  const hour = copy.dates.at(time.format(date), date.getHours() % 12 === 1)
  if (isOn(Date.now())) return hour
  if (isOn(Date.now() + DAY)) return copy.dates.tomorrow(hour)
  return copy.dates.on(day.format(date), hour)
}

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const ago = new Intl.RelativeTimeFormat('es', {numeric: 'auto', style: 'short'})

/** How long ago it was, while that is easier than the date. */
export function agoText(moment: number): string {
  const passed = Date.now() - moment
  if (passed < HOUR) return ago.format(-Math.max(0, Math.floor(passed / MINUTE)), 'minute')
  if (passed < 24 * HOUR) return ago.format(-Math.floor(passed / HOUR), 'hour')
  return day.format(moment)
}
