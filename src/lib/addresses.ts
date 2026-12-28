/** An address as people say it: «cafebrisa.cl» and, apart, «/menu». */
export interface Address {
  host: string
  /** Empty at the start of the site. */
  path: string
  isSecure: boolean
}

export function readAddress(url: string): Address {
  try {
    const {protocol, host, pathname, search, hash} = new URL(url)
    const path = `${pathname}${search}${hash}`
    return {
      host: host.replace(/^www\./, ''),
      path: path === '/' ? '' : decode(path),
      isSecure: protocol === 'https:',
    }
  } catch {
    return {host: url, path: '', isSecure: false}
  }
}

function decode(path: string): string {
  try {
    return decodeURIComponent(path)
  } catch {
    return path
  }
}
