import {
  File,
  FileCode,
  FileHeadphone,
  FileImage,
  FileSpreadsheet,
  FileText,
  FileVideoCamera,
  type LucideIcon,
} from 'lucide-react'
import {extensionOf, isImage} from '../lib/files.ts'

const ICONS: Record<string, LucideIcon> = {
  csv: FileSpreadsheet,
  tsv: FileSpreadsheet,
  xlsx: FileSpreadsheet,
  xls: FileSpreadsheet,
  pdf: FileText,
  md: FileText,
  txt: FileText,
  docx: FileText,
  html: FileCode,
  css: FileCode,
  json: FileCode,
  js: FileCode,
  py: FileCode,
  mp4: FileVideoCamera,
  mov: FileVideoCamera,
  webm: FileVideoCamera,
  mp3: FileHeadphone,
  m4a: FileHeadphone,
  wav: FileHeadphone,
}

export function FileIcon({path, className = 'size-4'}: {path: string; className?: string}) {
  const Icon = isImage(path) ? FileImage : (ICONS[extensionOf(path)] ?? File)
  return <Icon aria-hidden="true" className={`shrink-0 ${className}`} />
}
