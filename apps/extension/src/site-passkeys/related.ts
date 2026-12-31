import { publicSuffixes } from '@local/app/fill/match'
import { jsonOf, send } from '@local/app/sync/http'
import { websiteAddress } from '@y3p/core'
import { canWorkEverywhere, maySend } from '../permissions'

const MOST = 64 * 1024

async function allowed(): Promise<boolean> {
  return await canWorkEverywhere() && (!import.meta.env.FIREFOX || await maySend())
}

/** The label immediately before the longest public suffix, including private suffixes. */
function label(host: string, suffix: (name: string) => boolean): string {
  if (!host || host.length > 253 || suffix(host))
    return ''
  const parts = host.split('.')
  if (!parts.every(part => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(part)))
    return ''
  for (let i = 1; i < parts.length; i++) {
    if (suffix(parts.slice(i).join('.')))
      return parts[i - 1]!
  }
  return ''
}

/** WebAuthn Level 3 §5.11.1. Only for an RP outside the ordinary domain check. */
export async function relatedOrigin(rpId: string, origin: string): Promise<boolean> {
  try {
    if (typeof rpId !== 'string' || typeof origin !== 'string' || !origin.startsWith('https://') || websiteAddress(origin) !== origin)
      return false
    const { hostname } = new URL(origin)
    if (hostname === rpId || hostname.endsWith(`.${rpId}`))
      return false
    const suffix = await publicSuffixes()
    if (!label(hostname, suffix) || !label(rpId, suffix) || URL.parse(`https://${rpId}`)?.hostname !== rpId || !await allowed())
      return false

    const answer = await send({
      method: 'GET',
      url: `https://${rpId}/.well-known/webauthn`,
      signal: AbortSignal.timeout(700),
      // send cuts the answer short at this size. Reject a valid prefix of a longer file.
      most: MOST + 1,
    })
    const type = answer.headers.get('content-type')?.split(';')[0]?.trim().toLowerCase()
    if (answer.status !== 200 || type !== 'application/json' || answer.bytes.length > MOST)
      return false
    const origins = jsonOf(answer)?.origins
    if (!Array.isArray(origins) || !origins.every(value => typeof value === 'string'))
      return false

    const seen = new Set<string>()
    for (const value of origins) {
      const url = URL.parse(value)
      if (!url)
        continue
      const name = label(url.hostname, suffix)
      if (!name || (seen.size >= 5 && !seen.has(name)))
        continue
      seen.add(name)
      if (url.origin === origin)
        return await allowed()
    }
    return false
  }
  catch {
    return false
  }
}

/** Conditional requests can arrive in parallel. Keep no successful authorizations between requests. */
export function limitedChecks() {
  const recent: number[] = []
  const checking = new Set<number>()
  return async (tab: number, rpId: string, origin: string): Promise<boolean> => {
    const now = Date.now()
    while (recent.length && recent[0]! <= now - 60_000)
      recent.shift()
    if (checking.has(tab) || checking.size >= 4 || recent.length >= 16)
      return false
    checking.add(tab)
    recent.push(now)
    try {
      return await relatedOrigin(rpId, origin)
    }
    finally {
      checking.delete(tab)
    }
  }
}
