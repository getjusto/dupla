import {Copy, Globe, Image, Search, SquarePlus} from 'lucide-react'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import type {BrowserTab, PagePlace} from '../types/index.ts'
import {shortText} from './askAbout.ts'
import {useAfterMenu} from './ContextMenu.tsx'
import {copyText} from './clipboard.ts'
import {EditItems} from './FieldItems.tsx'
import {PageItems} from './PageItems.tsx'

const ICON = 'size-4'

/** What the right button offers inside a page: first what is under it, then the page. */
export function PagePlaceItems({
  tab,
  place: {link, image, selected, words, isField},
}: {
  tab: BrowserTab
  place: PagePlace
}) {
  const after = useAfterMenu()
  const {id, chatId} = tab
  return (
    <>
      {isField ? (
        <>
          <EditItems
            hasSelection={selected !== ''}
            onEdit={edit => after(() => app.edit(edit, id))}
          />
          <MenuSeparator />
        </>
      ) : null}
      {link ? (
        <>
          <MenuItem icon={<Globe className={ICON} />} onSelect={() => app.navigateTab(id, link)}>
            {copy.menu.openLink}
          </MenuItem>
          <MenuItem
            icon={<SquarePlus className={ICON} />}
            onSelect={() => app.openTab(chatId, link)}
          >
            {copy.menu.openInNewTab}
          </MenuItem>
          <MenuItem icon={<Copy className={ICON} />} onSelect={() => copyText(link)}>
            {copy.menu.copyLink}
          </MenuItem>
          <MenuSeparator />
        </>
      ) : null}
      {image ? (
        <>
          <MenuItem icon={<Image className={ICON} />} onSelect={() => app.openTab(chatId, image)}>
            {copy.menu.openImage}
          </MenuItem>
          <MenuSeparator />
        </>
      ) : null}
      {selected && !isField ? (
        <>
          <MenuItem
            icon={<Copy className={ICON} />}
            keys="⌘C"
            onSelect={() => after(() => app.edit('copy', id))}
          >
            {copy.files.copy}
          </MenuItem>
          <MenuItem
            icon={<Search className={ICON} />}
            onSelect={() => app.openTab(chatId, `? ${selected}`)}
          >
            {copy.menu.searchWeb}
          </MenuItem>
          <MenuSeparator />
        </>
      ) : null}
      <PageItems tab={tab} words={shortText(words)} />
    </>
  )
}
