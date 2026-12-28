import {readAddress} from '../lib/addresses.ts'
import {useWorkspace} from '../lib/appState.ts'
import {AdminIcon} from './AdminIcon.tsx'
import {ProjectLogo} from './ProjectLogo.tsx'

/** The logo of the project in its own pages, and the initial of any site that isn't of it. */
export function SiteIcon({url, size}: {url: string; size: 'tab' | 'row'}) {
  const {name, logo, adminUrl, siteUrl} = useWorkspace()
  const {host} = readAddress(url)
  const isAt = (address: string | null | undefined) =>
    Boolean(address) && readAddress(address ?? '').host === host
  const isOwn = isAt(siteUrl)
  if (!isOwn && isAt(adminUrl)) return <AdminIcon size={size} />
  return <ProjectLogo name={isOwn ? name : host} logo={isOwn ? logo : null} size={size} />
}
