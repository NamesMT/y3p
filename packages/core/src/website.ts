import type { Website } from './types'

/** The only hosts that may use `http`: this computer. */
const LOCAL_HOSTS = ['localhost', '127.0.0.1']

function hostOf(url: URL): string {
  return url.hostname.replace(/\.$/, '')
}

function parse(text: string): URL | null {
  if (text.includes('://')) {
    return URL.parse(text)
  }
  const rest = text.trim()
  const url = URL.parse(`https://${rest}`)
  // Read again, because the usual port is another one with `http`.
  return url && LOCAL_HOSTS.includes(hostOf(url))
    ? URL.parse(`http://${rest}`)
    : url
}

/**
 * The written form of a website address, or `null` if this cannot be one: see "Website addresses" in
 * section 8 of `spec/format.md`.
 *
 * Text without `://` gets `https://` in front, `localhost` and `127.0.0.1` get `http://`. One final
 * dot of the host is dropped. The core stores any text, so the client calls this before every
 * `addWebsite`.
 */
export function websiteAddress(text: string): string | null {
  const url = parse(text)
  if (!url) {
    return null
  }
  const host = hostOf(url)
  // Unlike the URL standard, Chrome takes a space and `*`, and writes them as `%20` and `%2A`.
  if (host === '' || host.endsWith('.') || host.includes('%')) {
    return null
  }
  if (url.protocol !== 'https:' && !(url.protocol === 'http:' && LOCAL_HOSTS.includes(host))) {
    return null
  }
  return `${url.protocol}//${host}${url.port && `:${url.port}`}`
}

/**
 * Whether an entry's website covers an origin. The origin has to come from the browser, never from
 * the page.
 *
 * `isPublicSuffix` comes from the client's copy of the Public Suffix List, with its private part. It
 * gets a host in lower case and punycode, and has to say `true` if it cannot tell.
 */
export function coversWebsite(
  website: Website,
  origin: string,
  isPublicSuffix: (host: string) => boolean,
): boolean {
  const { address, subdomains } = website
  if (websiteAddress(address) !== address || websiteAddress(origin) !== origin) {
    return false
  }
  if (origin === address) {
    return true
  }
  const stored = new URL(address)
  const page = new URL(origin)
  const isBelow = subdomains
    && page.protocol === stored.protocol
    && page.port === stored.port
    // No valid host ends in a dot and an IP address, so this is false for those.
    && page.hostname.endsWith(`.${stored.hostname}`)
    // `localhost` and other names without a dot
    && stored.hostname.includes('.')
  if (!isBelow) {
    return false
  }
  return belongsTogether(page.hostname, stored.hostname, isPublicSuffix)
}

/**
 * Whether a website may use passkeys for this RP ID. The origin has to come from the browser, never
 * from the page. `isPublicSuffix` as in `coversWebsite`.
 *
 * The core checks the same before it signs, but knows no public suffixes. So the client calls this
 * for every request, with the host of the origin if the website names no RP ID.
 */
export function coversRpId(
  rpId: string,
  origin: string,
  isPublicSuffix: (host: string) => boolean,
): boolean {
  if (websiteAddress(origin) !== origin) {
    return false
  }
  const { hostname } = new URL(origin)
  // An IP address can have no passkeys.
  if (/^[\d.]+$|:/.test(hostname)) {
    return false
  }
  if (rpId === hostname) {
    return true
  }
  return websiteAddress(`https://${rpId}`) === `https://${rpId}`
    && rpId.includes('.')
    && hostname.endsWith(`.${rpId}`)
    && belongsTogether(hostname, rpId, isPublicSuffix)
}

/** Whether the owner of `parent` also has `host`, which is below it. */
function belongsTogether(host: string, parent: string, isPublicSuffix: (host: string) => boolean): boolean {
  // Also between the two: `render.com` is no public suffix, but `app.render.com` is one.
  const labels = host.split('.')
  const last = labels.length - parent.split('.').length
  return !labels
    .slice(0, last + 1)
    .some((_label, index) => isPublicSuffix(labels.slice(index).join('.')))
}
