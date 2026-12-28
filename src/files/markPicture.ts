/** A part of a picture, from 0 to 1 of its sides. */
export interface Area {
  left: number
  top: number
  width: number
  height: number
}

/** Enough to see what was marked. */
const MAX_SIDE = 1600
const LINE = '#ef4444'

/** Two corners in any order, inside the picture. */
export function areaBetween(a: {x: number; y: number}, b: {x: number; y: number}): Area {
  const clamp = (value: number) => Math.max(0, Math.min(1, value))
  const [left, right] = [clamp(Math.min(a.x, b.x)), clamp(Math.max(a.x, b.x))]
  const [top, bottom] = [clamp(Math.min(a.y, b.y)), clamp(Math.max(a.y, b.y))]
  return {left, top, width: right - left, height: bottom - top}
}

/** The picture with a part of it marked, and the rest a little darker. */
export async function markPicture(image: HTMLImageElement, area: Area): Promise<Blob | null> {
  const {naturalWidth, naturalHeight} = image
  const scale = Math.min(1, MAX_SIDE / Math.max(naturalWidth, naturalHeight))
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(naturalWidth * scale)
  canvas.height = Math.round(naturalHeight * scale)
  const context = canvas.getContext('2d')
  if (!context) return null
  const {width, height} = canvas
  const box = [
    area.left * width,
    area.top * height,
    area.width * width,
    area.height * height,
  ] as const
  context.drawImage(image, 0, 0, width, height)
  context.fillStyle = 'rgb(0 0 0 / 35%)'
  // With a hole: what is marked keeps its colors.
  context.beginPath()
  context.rect(0, 0, width, height)
  context.rect(...box)
  context.fill('evenodd')
  context.strokeStyle = LINE
  context.lineWidth = Math.max(4, Math.max(width, height) / 250)
  context.strokeRect(...box)
  return new Promise(resolve => canvas.toBlob(resolve, 'image/png'))
}
