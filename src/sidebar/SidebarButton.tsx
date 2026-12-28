import {PanelLeft} from 'lucide-react'
import {IconButton} from '../components/Button.tsx'
import {copy} from '../copy.ts'
import {useSidebar} from './sidebarLayout.ts'

export function SidebarButton() {
  const {isOpen, toggle} = useSidebar()
  return (
    <IconButton label={isOpen ? copy.sidebar.hide : copy.sidebar.show} keys="⌘B" onClick={toggle}>
      <PanelLeft className="size-4" />
    </IconButton>
  )
}
