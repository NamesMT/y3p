import type { EntryView } from '@local/ui'
import type { PrfAsked, SiteCall, SiteCreate, SiteGet, WaitingCall } from './types'
import { coversRpId, coversWebsite } from '@y3p/core'
import { publicSuffixes } from '../fill/match'

// Which passkeys fit what a website asks for. The origin has to come from the browser.

/** The website that the passkey is for. `null`: not for y3p, and the browser then says what is wrong. */
export async function rpIdOf(call: SiteCall, origin: string, related?: WaitingCall['related']): Promise<string | null> {
  if (related) {
    return related.origin === origin && origin.startsWith('https://') && related.rpId === call.rpId
      ? related.rpId
      : null
  }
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

/** The input for the selected passkey takes precedence over one for all passkeys. */
export function prfOf(call: SiteCall, credentialId?: string): PrfAsked | null {
  if (call.type === 'create')
    return call.prf?.eval ?? null
  return credentialId && Object.hasOwn(call.prfFor, credentialId)
    ? call.prfFor[credentialId]!
    : call.prf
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
type Account = Pick<EntryView, 'account' | 'websites' | 'sitePasskey' | 'hasPassword'> & { id?: string, kind?: EntryView['kind'] }

export async function companions(entries: readonly EntryView[], entry: Account): Promise<EntryView[]> {
  const account = comparable(entry.account)
  if (!account || (entry.kind && entry.kind !== 'password'))
    return []
  const found = entries.filter(other => other.id !== entry.id && other.kind === 'password' && other.inTrashSince === null && comparable(other.account) === account)
  if (!found.length)
    return []
  const isPublicSuffix = await publicSuffixes()
  // Imports can put both a password and a passkey on a login.
  function matches(key: Account, login: Account): boolean {
    const { sitePasskey } = key
    return !!sitePasskey && (!login.sitePasskey || !!login.hasPassword)
      && login.websites.some(website => coversWebsite(website, `https://${sitePasskey.rpId}`, isPublicSuffix))
  }
  return found.filter(other => matches(entry, other) || matches(other, entry))
}
