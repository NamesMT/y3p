import type { RecoveryCodeView, VersionsView } from '@local/ui'
import type { EntrySummary, EntryType, HistoryField, RevealedVersion, Vault } from '@y3p/core'
import type { Source } from './entries'
import { deviceNames } from './entries'
import { isLocked, keyOf, reveal, revealSome, valueOf } from './locks'
import { VaultError } from './protocol'
import { codeViews } from './recovery-codes'

// The versions of the secrets of an entry. The list has no secret: a page asks for one at a time.

/** Ticks in a millisecond: section 2 of `spec/merging.md`. */
export const TICKS = 65_536n

/** How many replaced versions the core keeps: section 6 of `spec/merging.md`. */
const KEPT = 10

const secretOf: Record<EntryType, HistoryField> = { code: 'otp', password: 'password', token: 'token' }

/** The same in every page, also after another save. */
export const idOf = ({ stamp: { tick, device } }: RevealedVersion): string => `${tick}-${device.toHex()}`

function find(vault: Source, id: string, field: HistoryField, version: string): RevealedVersion {
  const found = revealSome(vault, id, field).find(one => idOf(one) === version)
  // Another page or device has cleared it.
  if (!found)
    throw new VaultError('Changed')
  return found
}

/** Those with versions that an entry of this type can have. */
function fieldsOf({ kind, hasCode, conflicts }: EntrySummary): HistoryField[] {
  return [
    ...new Set<HistoryField>([
      ...kind
        ? [secretOf[kind]]
        : [],
      ...hasCode
        ? ['otp' as const]
        : [],
      // It never changes, so only a conflict about its lock is something for the user.
      ...conflicts.includes('sitePasskey')
        ? ['sitePasskey' as const]
        : [],
      'siteRecoveryCodes',
      'notes',
    ]),
  ]
}

/** The newest first, for each field that has any. `Locked` if the entry has the extra lock, and nobody has given the key. */
export function versionsOf(vault: Source, id: string): VersionsView[] {
  const entry = vault.list().find(entry => entry.id.toHex() === id)
  if (!entry?.kind)
    throw new VaultError('NotFound')
  const devices = deviceNames(vault)
  // Earlier ones stay sealed after the lock was taken off.
  const show = isLocked(entry)
    ? reveal
    : revealSome
  return fieldsOf(entry).map(field => ({
    field,
    versions: show(vault, id, field).map((version, index) => ({
      id: idOf(version),
      at: Number(version.stamp.tick / TICKS) || null,
      device: devices.get(version.stamp.device.toHex()) || null,
      otp: version.otp,
      ...version.sitePasskey && {
        sitePasskey: {
          rpId: version.sitePasskey.rpId,
          userName: version.sitePasskey.userName,
          displayName: version.sitePasskey.displayName,
        },
      },
      current: version.current,
      conflicting: version.conflicting,
      // The next version replaces those of a conflict, but clears none of them.
      goesNext: index >= KEPT && !version.conflicting,
      unreadable: version.unreadable,
      locked: version.locked,
    })),
  })).filter(({ versions }) => versions.length)
}

export function versionText(vault: Source, id: string, field: HistoryField, version: string): { text: string, codes?: RecoveryCodeView[] } {
  const found = find(vault, id, field, version)
  return {
    text: valueOf(found),
    ...found.recoveryCodes && {
      codes: codeViews(found.recoveryCodes),
    },
  }
}

/**
 * Writes it again as the newest one. For the one in use, it only ends the conflict. `lost`: those that go for
 * good with it, as the user was told. If another one would go, nothing is done.
 */
export function chooseVersion(vault: Vault, id: string, field: HistoryField, version: string, lost: string[]): void {
  const { stamp } = find(vault, id, field, version)
  const going = revealSome(vault, id, field).slice(KEPT).filter(({ conflicting }) => !conflicting).map(idOf)
  if (going.some(one => one !== version && !lost.includes(one)))
    throw new VaultError('Changed')
  const key = keyOf(vault, id)
  if (key)
    vault.chooseVersionLocked(key, field, stamp)
  else
    vault.chooseVersion(Uint8Array.fromHex(id), field, stamp)
}
