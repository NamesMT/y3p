// merging.md, sections 9 and 14, and codes.md, section 4: uploads, the notice, and what comes before a pairing code.

import type { Vault, VaultFile } from './vault.ts'
import { compare, equal } from './bytes.ts'
import { knownFiles } from './clock.ts'
import { newestKnown } from './edit.ts'
import { check, VaultError } from './errors.ts'
import { checkStoredSize } from './file.ts'
import { failureOf } from './round.ts'
import { slotsFingerprint, writeSlots } from './slots.ts'
import { addUpload, checkTakesEdits, copyOf, devicesOf, digestOf, lookUp, MAX_UPLOAD_BYTES, ownUploads, readVaultFile, sealVault, shortOf } from './vault.ts'

const MINUTE = 60_000n

type KnownUpload = [deviceId: Uint8Array, sequence: bigint, short: Uint8Array]

export function needsUpload(vault: Vault): boolean {
  const last = vault.notes.get(7n) as [bigint, Uint8Array] | undefined
  return last === undefined || !equal(last[1], digestOf(vault))
}

export const canUpload = (vault: Vault): boolean => vault.saved !== undefined && vault.saved.size <= MAX_UPLOAD_BYTES

export type FirstStep = 'continue' | 'round' | 'NotRecognised' | 'NeedsNewerVersion'

/** Step 1, with this device's own file as storage gave it, or `null` if there is none. */
export function checkOwnUpload(vault: Vault, stored: Uint8Array | null): FirstStep {
  if (stored === null)
    return 'continue'
  let file: VaultFile
  try {
    checkStoredSize(stored)
    file = readVaultFile(stored, vault.vaultKey, vault)
  }
  catch (error) {
    if (!(error instanceof VaultError))
      throw error
    const report = failureOf(stored, error, false)
    return report === 'Unreadable'
      ? 'continue'
      : report
  }
  const isKnown = ownUploads(vault.notes).some(([, short]) => equal(short, shortOf(file.fingerprint)))
    || (vault.saved && equal(vault.saved.fingerprint, file.fingerprint))
  return isKnown
    ? 'continue'
    : 'round'
}

/** Step 2, for an open vault: the saved file has its mark. */
export function markStarted(vault: Vault): Vault {
  const copy = copyOf(vault)
  addUpload(copy.notes, copy.saved!)
  return copy
}

/** Step 4. */
export function markFinished(vault: Vault, uploaded: VaultFile, now: bigint): Vault {
  // Section 14: the file with the notice is never finished.
  if (!vault.saved || uploaded.notes.has(6n) || !equal(vault.saved.fingerprint, uploaded.fingerprint))
    return vault
  const copy = copyOf(vault)
  const digest = digestOf(uploaded)
  copy.notes.set(7n, [uploaded.sequence, digest])
  copy.finished = {
    digest,
    clock: now,
    repeats: vault.finished && equal(vault.finished.digest, digest)
      ? vault.finished.repeats + 1
      : 0,
  }
  return copy
}

/** "Waiting": when an automatic upload may start, or `undefined` if it need not wait. */
export function waitsUntil({ finished, ...vault }: Vault, now: bigint): bigint | undefined {
  if (!finished || !equal(finished.digest, digestOf(vault)))
    return undefined
  const minutes = finished.repeats < 6
    ? 2n ** BigInt(finished.repeats)
    : 60n
  const end = finished.clock + minutes * MINUTE
  return now < finished.clock || now >= end
    ? undefined
    : end
}

/** Section 14, "The notice": the one file that has it. The vault itself does not. */
export function sealNotice(vault: Vault, kind: bigint, fileSalt: Uint8Array, nonce: Uint8Array): Uint8Array {
  checkTakesEdits(vault)
  const notes = new Map(vault.notes).set(6n, [kind, vault.clock.now])
  return sealVault(vault, fileSalt, nonce, notes)
}

/** codes.md, section 4: keys 4 and 5 of a pairing code, after step 4 of the checks before it. */
export function pairingParts(vault: Vault, stored: Uint8Array | null): { slots: Uint8Array, files: KnownUpload[] } {
  if (needsUpload(vault)) // 1
    check(canUpload(vault), 'TooLarge')
  check(stored !== null, 'NotFound') // 3
  const last = vault.notes.get(7n) as [bigint, Uint8Array] | undefined
  const file = readStored(vault, stored)
  const upload = ownUploads(vault.notes).find(([sequence]) => sequence === last?.[0])
  check(file !== undefined && upload !== undefined && equal(upload[1], shortOf(file.fingerprint)), 'StorageChanged') // 4
  const devices = knownFiles(vault.notes).map(([device]) => device).filter((device, i, all) =>
    all.findIndex(other => equal(other, device)) === i
    && !lookUp(devicesOf(vault.shared), device)?.has(4n)
    && newestKnown(vault.notes, device)[0] > 0n)
  const files: KnownUpload[] = devices.map(device => [
    device,
    ...newestKnown(vault.notes, device),
  ])
  files.push([
    vault.deviceId,
    file.sequence,
    shortOf(file.fingerprint),
  ])
  files.sort(([a], [b]) => compare(a, b))
  return {
    slots: slotsFingerprint(writeSlots(file.slots)),
    files,
  }
}

function readStored(vault: Vault, stored: Uint8Array): VaultFile | undefined {
  try {
    checkStoredSize(stored)
    return readVaultFile(stored, vault.vaultKey, vault)
  }
  catch {
    return undefined
  }
}
