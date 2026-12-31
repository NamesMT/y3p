import type { SitePasskeyView } from '@local/ui'
import { publicSuffixes } from '@local/app/fill/match'
import { coversRpId } from '@y3p/core'

export const SIGNALS = 'site-signals'
export const SIGNAL_LIFETIME = 15 * 60_000

type Hint
  = | { kind: 'unknown', credentialId: string }
    | { kind: 'accepted', userId: string, accepted: string[] }
    | { kind: 'details', userId: string, name: string, displayName: string }

export type SiteSignal = Hint & { origin: string, rpId: string, id: string, at: number }

function validId(value: unknown, bytes: number): value is string {
  if (typeof value !== 'string' || !value.length || value.length > Math.ceil(bytes * 4 / 3) || !/^[\w-]+$/.test(value))
    return false
  try {
    return Uint8Array.fromBase64(value, { alphabet: 'base64url' }).toBase64({ alphabet: 'base64url', omitPadding: true }) === value
  }
  catch {
    return false
  }
}

function label(value: unknown): value is string {
  return typeof value === 'string' && value.length <= 256 && !!value.trim() && !/[\p{Cc}\p{Bidi_Control}]/u.test(value)
}

function hintOf(method: string, options: Record<string, unknown>): Hint | null {
  const { credentialId, userId, name, displayName, allAcceptedCredentialIds: accepted } = options
  if (method === 'signalUnknownCredential' && validId(credentialId, 1023))
    return { kind: 'unknown', credentialId }
  if (!validId(userId, 64))
    return null
  if (method === 'signalCurrentUserDetails' && label(name) && label(displayName)) {
    return {
      kind: 'details',
      userId,
      name,
      displayName,
    }
  }
  // Never truncate an accepted list: a missing ID changes the meaning.
  if (method === 'signalAllAcceptedCredentials' && Array.isArray(accepted) && accepted.length <= 200
    && Array.from(accepted).every(id => validId(id, 1023)) && accepted.join('').length <= 16_384) {
    return { kind: 'accepted', userId, accepted }
  }
  return null
}

export function signalOf(origin: string, method: string, options: unknown, isPublicSuffix: (name: string) => boolean): SiteSignal | null {
  if (!options || typeof options !== 'object')
    return null
  const fields = options as Record<string, unknown>
  const { rpId } = fields
  // No related-origin lookup for an unsolicited hint.
  if (typeof rpId !== 'string' || rpId.length > 253 || !coversRpId(rpId, origin, isPublicSuffix))
    return null
  const hint = hintOf(method, fields)
  return hint && {
    ...hint,
    rpId,
    origin,
    id: crypto.randomUUID(),
    at: Date.now(),
  }
}

export function concerns(signal: SiteSignal, key: SitePasskeyView): boolean {
  if (signal.rpId !== key.rpId || key.isUnknown || key.createdAt > signal.at || signal.at + SIGNAL_LIFETIME <= Date.now())
    return false
  if (signal.kind === 'unknown')
    return signal.credentialId === key.credentialId
  if (signal.userId !== key.userHandle)
    return false
  return signal.kind === 'accepted'
    ? !signal.accepted.includes(key.credentialId)
    : signal.name !== key.userName || signal.displayName !== key.displayName
}

export function withSignal(previous: SiteSignal[], next: SiteSignal): SiteSignal[] {
  return [
    next,
    ...previous.filter((old) => {
      if (old.origin !== next.origin || old.rpId !== next.rpId)
        return true
      if (old.kind === 'unknown') {
        return next.kind === 'unknown'
          ? next.credentialId !== old.credentialId
          : next.kind !== 'accepted' || !next.accepted.includes(old.credentialId)
      }
      return next.kind !== old.kind || next.userId !== old.userId
    }),
  ].slice(0, 16)
}

// Remember a bounded number of website reports, whether or not there is a vault or a match.
// Only the popup checks against entries. A report can never change them.
export function readSignals(change?: (signals: SiteSignal[]) => SiteSignal[]): Promise<SiteSignal[]> {
  return navigator.locks.request(SIGNALS, async () => {
    const { session } = chrome.storage
    const previous = (await session.get(SIGNALS))[SIGNALS] as SiteSignal[] | undefined
    const fresh = (previous ?? []).filter(signal => signal.at + SIGNAL_LIFETIME > Date.now())
    const signals = change
      ? change(fresh)
      : fresh
    if (change || (previous && previous.length !== signals.length))
      await session.set({ [SIGNALS]: signals })
    return signals
  })
}

export async function keepSignal(origin: string, method: string, options: unknown): Promise<void> {
  const signal = signalOf(origin, method, options, await publicSuffixes())
  if (signal)
    await readSignals(previous => withSignal(previous, signal))
}
