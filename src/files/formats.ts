/** What the app knows of each type of file: how it shows it and how it is called. */
import {copy} from '../copy.ts'
import {extensionOf} from '../lib/files.ts'

export type Format =
  | 'image'
  | 'video'
  | 'audio'
  | 'pdf'
  | 'table'
  | 'markdown'
  | 'html'
  | 'text'
  /** Of Excel and Word: the app reads them, not the interface. */
  | 'sheets'
  | 'document'
  | 'other'

/** The type that WebKit needs to show the bytes of a file. */
export const MIME_TYPES: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  webp: 'image/webp',
  gif: 'image/gif',
  avif: 'image/avif',
  svg: 'image/svg+xml',
  mp4: 'video/mp4',
  mov: 'video/quicktime',
  webm: 'video/webm',
  mp3: 'audio/mpeg',
  m4a: 'audio/mp4',
  wav: 'audio/wav',
  pdf: 'application/pdf',
}

const FORMATS: Record<string, Format> = {
  pdf: 'pdf',
  xlsx: 'sheets',
  xlsm: 'sheets',
  xls: 'sheets',
  ods: 'sheets',
  docx: 'document',
  doc: 'document',
  rtf: 'document',
  odt: 'document',
  csv: 'table',
  tsv: 'table',
  md: 'markdown',
  html: 'html',
  txt: 'text',
  json: 'text',
  css: 'text',
  yaml: 'text',
  yml: 'text',
  xml: 'text',
}

export function formatOf(path: string): Format {
  const extension = extensionOf(path)
  const [media] = MIME_TYPES[extension]?.split('/') ?? []
  if (media === 'image' || media === 'video' || media === 'audio') return media
  return FORMATS[extension] ?? 'other'
}

const {kinds} = copy.files

/** The ones people know by the name of their program. */
const KINDS: Record<string, string> = {
  xlsx: 'Excel',
  xls: 'Excel',
  docx: 'Word',
  doc: 'Word',
  pptx: 'PowerPoint',
  ppt: 'PowerPoint',
  pages: 'Pages',
  numbers: 'Numbers',
  key: 'Keynote',
  pdf: 'PDF',
}

/** What a file is, in the words of the person. */
export function kindOf(path: string): string {
  const extension = extensionOf(path)
  const format = formatOf(path)
  const known = KINDS[extension]
  if (known) return known
  return format === 'other' ? extension.toUpperCase() || kinds.other : kinds[format]
}

const sizes = new Intl.NumberFormat('es', {maximumFractionDigits: 1})

export function sizeText(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`
  if (bytes < 1_000_000) return `${sizes.format(Math.round(bytes / 1000))} KB`
  return `${sizes.format(bytes / 1_000_000)} MB`
}
