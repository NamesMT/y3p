import type { VersionsView } from '@local/ui'
import type { EntrySummary, EntryType, HistoryField, RevealedVersion, Vault } from '@y3p/core'
import type { Source } from './entries'
import { deviceNames } from './entries'
import { VaultError } from './protocol'

// The versions of the secrets of an entry. The list has no secret: a page asks for one at a time.

/** Ticks in a millisecond: section 2 of `spec/merging.md`. */
export const TICKS = 65_536n

/** How many replaced versions the core keeps: section 6 of `spec/merging.md`. */
const KEPT = 10

const secretOf: Record<EntryType, HistoryField> = { code: 'otp', password: 'password', token: 'token' }

/** The same in every page, also after another save. */
const idOf = ({ stamp: { tick, device } }: RevealedVersion): string => `${tick}-${device.toHex()}`

function find(vault: Source, id: string, field: HistoryField, version: string): RevealedVersion {
  const found = vault.reveal(Uint8Array.fromHex(id), field).find(one => idOf(one) === version)
  // Another page or device has cleared it.
  if (!found)
    throw new VaultError('Changed')
  return found
}

/** Those with versions that an entry of this type can have. */
function fieldsOf({ kind, hasCode }: EntrySummary): HistoryField[] {
  return [
    ...new Set<HistoryField>([
      ...kind
        ? [secretOf[kind]]
        : [],
      ...hasCode
        ? ['otp' as const]
        : [],
      'notes',
    ]),
  ]
}

/** The newest first, for each field that has any. */
export function versionsOf(vault: Source, id: string): VersionsView[] {
  const entry = vault.list().find(entry => entry.id.toHex() === id)
  if (!entry?.kind)
    throw new VaultError('NotFound')
  const devices = deviceNames(vault)
  return fieldsOf(entry).map(field => ({
    field,
    versions: vault.reveal(entry.id, field).map((version, index) => ({
      id: idOf(version),
      at: Number(version.stamp.tick / TICKS) || null,
      device: devices.get(version.stamp.device.toHex()) || null,
      otp: version.otp,
      current: version.current,
      conflicting: version.conflicting,
      // The next version replaces those of a conflict, but clears none of them.
      goesNext: index >= KEPT && !version.conflicting,
    })),
  })).filter(({ versions }) => versions.length)
}

export function versionText(vault: Source, id: string, field: HistoryField, version: string): { text: string } {
  return { text: find(vault, id, field, version).value }
}

/**
 * Writes it again as the newest one. For the one in use, it only ends the conflict. `lost`: those that go for
 * good with it, as the user was told. If another one would go, nothing is done.
 */
export function chooseVersion(vault: Vault, id: string, field: HistoryField, version: string, lost: string[]): void {
  const { stamp } = find(vault, id, field, version)
  const going = vault.reveal(Uint8Array.fromHex(id), field).slice(KEPT).filter(({ conflicting }) => !conflicting).map(idOf)
  if (going.some(one => one !== version && !lost.includes(one)))
    throw new VaultError('Changed')
  vault.chooseVersion(Uint8Array.fromHex(id), field, stamp)
}
