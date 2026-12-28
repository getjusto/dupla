import {ClipboardPaste, Copy, Scissors, TextSelect} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app, type Edit} from '../lib/app.ts'
import {useAfterMenu} from './ContextMenu.tsx'
import type {FieldPlace} from './place.ts'

/** The actions of every text field, as in the rest of the Mac. */
export function FieldItems({place: {corrections, hasSelection}}: {place: FieldPlace}) {
  const after = useAfterMenu()
  return (
    <>
      {corrections.length ? (
        <>
          {corrections.map(word => (
            <MenuItem
              key={word}
              // As if it was written: the field hears it, and it can be undone.
              onSelect={() => after(() => document.execCommand('insertText', false, word))}
            >
              <span className="font-medium">{word}</span>
            </MenuItem>
          ))}
          <MenuSeparator />
        </>
      ) : null}
      <EditItems hasSelection={hasSelection} onEdit={edit => after(() => app.edit(edit))} />
    </>
  )
}

/** Cut, copy, paste and select all. Of a field here, or of one in a page of the browser. */
export function EditItems({
  hasSelection,
  onEdit,
}: {
  hasSelection: boolean
  onEdit: (edit: Edit) => void
}) {
  return (
    <>
      <MenuItem
        icon={<Scissors className="size-4" />}
        keys="⌘X"
        isDisabled={!hasSelection}
        onSelect={() => onEdit('cut')}
      >
        {copy.menu.cut}
      </MenuItem>
      <MenuItem
        icon={<Copy className="size-4" />}
        keys="⌘C"
        isDisabled={!hasSelection}
        onSelect={() => onEdit('copy')}
      >
        {copy.files.copy}
      </MenuItem>
      <MenuItem
        icon={<ClipboardPaste className="size-4" />}
        keys="⌘V"
        onSelect={() => onEdit('paste')}
      >
        {copy.menu.paste}
      </MenuItem>
      <MenuItem
        icon={<TextSelect className="size-4" />}
        keys="⌘A"
        onSelect={() => onEdit('selectAll')}
      >
        {copy.menu.selectAll}
      </MenuItem>
    </>
  )
}
