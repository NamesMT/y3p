import type { Website } from '@y3p/core'
import { coversWebsite } from '@y3p/core'

type IsPublicSuffix = (host: string) => boolean

let loading: Promise<IsPublicSuffix> | null = null

/**
 * Whether different people can have names below a host, by the Public Suffix List with its private part. It is
 * read only once, and only when it is needed. `true` if the list cannot tell, also when it cannot be read:
 * then only exact addresses match.
 */
export async function publicSuffixes(): Promise<IsPublicSuffix> {
  loading ??= read()
  try {
    return await loading
  }
  catch {
    loading = null
    return () => true
  }
}

async function read(): Promise<IsPublicSuffix> {
  // The build of the app makes this file, with `scripts/public-suffixes.mjs`.
  const response = await fetch('/public-suffixes.txt')
  const rules = new Set((await response.text()).split('\n'))
  if (!response.ok || !rules.has('com'))
    throw new Error('The Public Suffix List cannot be read')

  return (host) => {
    const last = host.slice(host.lastIndexOf('.') + 1)
    if (last === host || !(rules.has(last) || rules.has(`*.${last}`)))
      return true
    if (rules.has(`!${host}`))
      return false
    return rules.has(host)
      || rules.has(`*${host.slice(host.indexOf('.'))}`)
      // Not a public suffix itself, but all names directly below it are.
      || rules.has(`*.${host}`)
  }
}

/** The entries of which a website covers this origin. The origin has to come from the browser. */
export async function matching<T extends { websites: Website[] }>(entries: T[], origin: string): Promise<T[]> {
  const covering = (isPublicSuffix: IsPublicSuffix) => entries.filter(({ websites }) =>
    websites.some(website => coversWebsite(website, origin, isPublicSuffix)))
  const surely = covering(() => true)
  // For most pages, the list changes nothing.
  return covering(() => false).length === surely.length
    ? surely
    : covering(await publicSuffixes())
}

/** The registrable domain of an origin, such as `example.com`, or the origin itself if it has none. */
export async function siteOf(origin: string): Promise<string> {
  const isPublicSuffix = await publicSuffixes()
  const parts = new URL(origin).hostname.split('.')
  for (let length = 2; length <= parts.length; length++) {
    const [name, above] = [length, length - 1].map(length => parts.slice(-length).join('.')) as [string, string]
    if (isPublicSuffix(above) && !isPublicSuffix(name))
      return name
  }
  return origin
}

/** An account as `spec/merging.md`, section 6, compares it: each character in lower case, not the whole text */
export const comparable = (account: string | null): string => Array.from((account ?? '').replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '').normalize('NFKC'), letter => letter.toLowerCase()).join('')
export const isSameAccount = (one: string, other: string): boolean => comparable(one) === comparable(other)

/** Whether a form may offer "and subdomains" for an address in its written form. */
export async function canCoverSubdomains(address: string): Promise<boolean> {
  const url = URL.parse(address)
  return !!url && coversWebsite({ address, subdomains: true }, `${url.protocol}//subdomain.${url.host}`, await publicSuffixes())
}
