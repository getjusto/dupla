import {FileDown, Printer} from 'lucide-react'
import {MenuItem} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {useFileActions} from '../files/fileActions.ts'

/** Something on paper, or as PDF with the files. */
export function PrintItems({
  name,
  make,
  keys,
}: {
  /** Of the PDF, without its ending. */
  name: string
  make: () => string | Promise<string>
  /** Where the keys do the same. */
  keys?: string
}) {
  const {savePdf, print} = useFileActions()
  return (
    <>
      <MenuItem icon={<FileDown className="size-4" />} onSelect={() => savePdf(name, make)}>
        {copy.print.savePdf}
      </MenuItem>
      <MenuItem icon={<Printer className="size-4" />} keys={keys} onSelect={() => print(make)}>
        {copy.print.print}
      </MenuItem>
    </>
  )
}
