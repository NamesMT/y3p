import { address } from '../entry/texts'

/** The app knows the public suffixes. Without a registrable domain, emphasize the whole host. */
export type PasskeyWebsite = string | { host: string, domain: string, relatedRpId?: string }

export function websiteParts(website: PasskeyWebsite) {
  const host = address(typeof website === 'string'
    ? website
    : website.host)
  const domain = typeof website === 'string'
    ? ''
    : website.domain
  const suffix = host.match(/:\d+$/)?.[0] ?? ''
  const name = host.slice(0, host.length - suffix.length)
  const prefix = domain && name.endsWith(`.${domain}`)
    ? name.slice(0, -domain.length)
    : ''
  return {
    prefix,
    domain: name.slice(prefix.length),
    suffix,
  }
}
