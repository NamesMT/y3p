import type { EntryView } from '@local/ui'
import type { SiteCall, SiteCreate, SiteGet } from './types'
import { coversRpId, coversWebsite } from '@y3p/core'
import { publicSuffixes } from '../fill/match'

// Which passkeys fit what a website asks for. The origin has to come from the browser.

/** The website that the passkey is for. `null`: not for y3p, and the browser then says what is wrong. */
export async function rpIdOf(call: SiteCall, origin: string): Promise<string | null> {
  const host = URL.parse(origin)?.hostname
  if (!host)
    return null
  const rpId = call.rpId ?? host
  // An exact match needs no Public Suffix List.
  return coversRpId(rpId, origin, rpId === host
    ? () => true
    : await publicSuffixes())
    ? rpId
    : null
}

function usable({ inTrashSince, sitePasskey }: EntryView, rpId: string) {
  return inTrashSince === null && !!sitePasskey && sitePasskey.rpId === rpId
}

/** The entries whose passkey can sign in, the newest first */
export function fitting(entries: readonly EntryView[], { allow }: SiteGet, rpId: string): EntryView[] {
  return entries
    .filter(entry => usable(entry, rpId) && !entry.sitePasskey!.isUnknown && (allow.length
      ? allow.includes(entry.sitePasskey!.credentialId)
      // Without a user handle, the website has to name it.
      : entry.sitePasskey!.userHandle !== ''))
    .sort((a, b) => b.sitePasskey!.createdAt - a.sitePasskey!.createdAt)
}

/** The entry with a passkey that the website already knows. It does not want another one then. */
export function excluded(entries: readonly EntryView[], { exclude }: SiteCreate, rpId: string): EntryView | null {
  return entries.find(entry => usable(entry, rpId) && exclude.includes(entry.sitePasskey!.credentialId)) ?? null
}

/** As the core compares accounts in an import */
const comparable = (account: string | null) => (account ?? '').trim().normalize('NFKC').toLowerCase()

/** The other entries of the same account: the passwords of a passkey, or the passkeys of a password. */
export async function companions(
  entries: readonly EntryView[],
  entry: Pick<EntryView, 'account' | 'websites' | 'sitePasskey'> & { id?: string },
): Promise<EntryView[]> {
  const account = comparable(entry.account)
  const found = entries.filter(other => other.id !== entry.id && other.inTrashSince === null
    && !!other.sitePasskey !== !!entry.sitePasskey && account && comparable(other.account) === account)
  if (!found.length)
    return []
  const isPublicSuffix = await publicSuffixes()
  return found.filter((other) => {
    const [passkey, login] = entry.sitePasskey
      ? [entry.sitePasskey, other]
      : [other.sitePasskey!, entry]
    return login.websites.some(website => coversWebsite(website, `https://${passkey.rpId}`, isPublicSuffix))
  })
}
