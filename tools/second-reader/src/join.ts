// format.md, section 6, "Finding the key among several files", and merging.md, section 10: new devices.

import type { Value } from './cbor.ts'
import type { Clock } from './clock.ts'
import type { SlotRandom } from './edit.ts'
import type { OpenedHeader } from './file.ts'
import type { Report, StoredFile } from './round.ts'
import type { Credential, Slot } from './slots.ts'
import type { Vault, VaultFile } from './vault.ts'
import { readBody } from './body.ts'
import { compare, equal, hex } from './bytes.ts'
import { addOwnRecord, checkName, emptyNotes, emptyShared, passwordSlot, recoverySlot } from './edit.ts'
import { check, VaultError } from './errors.ts'
import { compareStamps } from './fields.ts'
import { checkStoredSize, openBody, openFile, readHeader } from './file.ts'
import { runRound } from './round.ts'
import { checkCredential, isLaterPassword, openSlot, slotsFingerprint, writeSlots } from './slots.ts'
import { devicesOf, lookUp } from './vault.ts'

export type { SlotRandom }

const MAX_FILES = 64
const MAX_PASSWORD_GROUPS = 16

export type KeySource = Credential | { vaultKey: Uint8Array }

/** Key 4 and key 5 of a pairing code. */
export interface PairingCode {
  slots: Uint8Array
  files: [Uint8Array, bigint, Uint8Array][]
}

interface Candidate {
  deviceId: Uint8Array
  header: OpenedHeader
  slot: Slot
  isExpected: boolean
}

function slotFor(credential: KeySource, slots: Slot[]): Slot {
  return 'recoveryCode' in credential
    ? recoverySlot(slots)
    : passwordSlot(slots)
}

function sameSlot(a: Slot, b: Slot): boolean {
  return compareStamps([a.tick, a.deviceId], [b.tick, b.deviceId]) === 0 && equal(a.contents, b.contents)
}

const isError = (error: unknown): error is VaultError => error instanceof VaultError

export interface FoundKey {
  vaultKey: Uint8Array
  /** The slot that the credential opened. A held vault key opens none. */
  opened?: Slot
}

/** The vault key that opens one of the files. */
export function findKey(vaultId: Uint8Array, files: StoredFile[], credential: KeySource, expectedSlots?: Uint8Array): FoundKey {
  const ids = files.map(({ deviceId }) => hex(deviceId))
  check(new Set(ids).size === ids.length, 'InvalidValue')
  if ('vaultKey' in credential) // 1
    check(credential.vaultKey.length === 32, 'InvalidValue')
  else
    checkCredential(credential)

  const candidates = files.flatMap(({ deviceId, file }): Candidate[] => { // 2
    try {
      checkStoredSize(file)
      const header = readHeader(file, { vaultId, deviceId })
      return [
        {
          deviceId,
          header,
          slot: slotFor(credential, header.slotList), // 3
          isExpected: expectedSlots !== undefined && equal(slotsFingerprint(header.slots), expectedSlots),
        },
      ]
    }
    catch (error) {
      if (!isError(error))
        throw error
      return []
    }
  })
  check(candidates.length > 0, 'NotFound')
  const hasExpected = candidates.some(({ isExpected }) => isExpected)
  const isHeld = 'vaultKey' in credential

  const expectedFirst = (a: Candidate, b: Candidate): number => Number(b.isExpected) - Number(a.isExpected)
  let groups: Candidate[][] = [] // 4
  for (const candidate of candidates) {
    const group = groups.find(([first]) => isHeld || sameSlot(first!.slot, candidate.slot))
    if (group)
      group.push(candidate)
    else
      groups.push([candidate])
  }
  const isExpectedGroup = (group: Candidate[]): boolean => group.some(({ isExpected }) => isExpected)
  groups.sort((a, b) => {
    const [x, y] = [a[0]!.slot, b[0]!.slot]
    return Number(isExpectedGroup(b)) - Number(isExpectedGroup(a))
      || compareStamps([y.tick, y.deviceId], [x.tick, x.deviceId])
      || compare(y.contents, x.contents)
  })
  for (const group of groups)
    group.sort((a, b) => expectedFirst(a, b) || compare(a.deviceId, b.deviceId))

  const kept = groups.flat().slice(0, MAX_FILES) // 5
  groups = groups.map(group => group.filter(file => kept.includes(file))).filter(group => group.length > 0)
  let wasLimited = candidates.length > MAX_FILES
  if ('password' in credential && groups.length > MAX_PASSWORD_GROUPS) {
    groups = groups.slice(0, MAX_PASSWORD_GROUPS)
    wasLimited = true
  }

  let needsNewer = false // 6
  let hadMatch = false
  for (const group of groups) {
    let vaultKey: Uint8Array
    try {
      vaultKey = 'vaultKey' in credential
        ? credential.vaultKey
        : openSlot(vaultId, group[0]!.slot, credential).vaultKey
    }
    catch (error) {
      if (!isError(error))
        throw error
      needsNewer ||= error.code === 'NeedsNewerVersion'
      hadMatch ||= error.code === 'Damaged'
      continue
    }
    hadMatch = true
    for (const { header } of kept) {
      try {
        const contents = openBody(header, vaultKey)
        check(header.minReader === 1, 'NeedsNewerVersion')
        readBody(contents, 1, header.deviceId)
        return isHeld
          ? { vaultKey }
          : { vaultKey, opened: group[0]!.slot }
      }
      catch (error) {
        if (!isError(error))
          throw error
        needsNewer ||= error.code === 'NeedsNewerVersion'
      }
    }
  }
  check(!needsNewer, 'NeedsNewerVersion') // 7
  check(!wasLimited, 'TooLarge')
  check(!hadMatch, 'Damaged')
  check(expectedSlots === undefined || hasExpected, 'StorageChanged')
  return check(false, 'WrongCredential') as never
}

export interface NewDevice {
  deviceId: Uint8Array
  name: string
  clockOf: (notes: Vault['notes']) => Clock
}

function emptyVault(vaultId: Uint8Array, vaultKey: Uint8Array, deviceId: Uint8Array, clock: Clock): Vault {
  return {
    vaultId,
    deviceId,
    vaultKey,
    shared: emptyShared(),
    notes: emptyNotes(),
    slots: [],
    next: 1n,
    isReadOnly: false,
    isRemoved: false,
    clock,
  }
}

function checkDeviceName({ name }: NewDevice): void {
  check(name.isWellFormed(), 'InvalidValue')
  checkName(name)
}

interface Created {
  vault: Vault
  reports: Report[]
  /** The devices whose removal a restored backup does not keep. */
  notRemoved: Uint8Array[]
}

function create(vaultId: Uint8Array, { vaultKey, opened }: FoundKey, files: StoredFile[], listed: Uint8Array[] | null, credential: KeySource, device: NewDevice, code: PairingCode | undefined, isBackup: boolean): Created {
  const isUsed = (ids: Uint8Array[]): boolean => ids.some(id => equal(id, device.deviceId))
  check(!isUsed([
    ...listed ?? [],
    ...files.map(({ deviceId }) => deviceId),
  ]), 'InvalidValue') // 2
  // The check of the clock comes after the round, so nothing of it counts before.
  const unchecked = {
    ...device.clockOf(emptyNotes()),
    looksWrong: true,
  }
  const empty = emptyVault(vaultId, vaultKey, device.deviceId, unchecked)
  const { state, error, vault, reports, files: merged, genuine } = runRound(empty, { // 3
    files,
    listed,
    newId: device.deviceId,
    answered: [],
    wanted: [],
    codeFiles: code?.files,
    isBackup,
    isJoining: true,
  })
  check(state !== 'refused', error ?? 'Damaged')
  check(lookUp(devicesOf(vault.shared), device.deviceId) === undefined, 'InvalidValue')
  const notRemoved = isBackup
    ? devicesOf(vault.shared).filter(([, record]) => record.has(4n)).map(([id]) => id)
    : []
  if (isBackup) {
    vault.shared.set(2n, devicesOf(vault.shared).map(([id, record]) => {
      const rest = new Map(record)
      rest.delete(4n)
      return [id, rest] as Value[]
    }))
  }

  if (!('vaultKey' in credential)) { // 4
    const slot = slotFor(credential, vault.slots)
    check(!isLaterPassword(slot), 'NeedsNewerVersion')
    let mergedKey: Uint8Array
    try {
      mergedKey = openSlot(vaultId, slot, credential).vaultKey
    }
    catch (error) {
      if (!isError(error))
        throw error
      return check(false, 'WrongCredential') as never
    }
    check(equal(mergedKey, vaultKey), 'WrongCredential')
    reportOtherSlots(vault, genuine.filter(file => sameSlot(slotFor(credential, file.slots), opened!)), reports)
  }
  if (code && !merged.some(file => equal(slotsFingerprint(writeSlots(file.slots)), code.slots))) // 5
    reports.push(['SlotsNotExpected'])
  vault.clock = device.clockOf(vault.notes)
  addOwnRecord(vault, device.name) // 6
  if (!vault.clock.looksWrong && vault.clock.now > (vault.notes.get(4n) as bigint))
    vault.notes.set(4n, vault.clock.now)
  return { vault, reports, notRemoved }
}

/** Step 4: the slots that at least one of these files has another one of. */
function reportOtherSlots(vault: Vault, files: VaultFile[], reports: Report[]): void {
  for (const [name, slotOf] of [
    ['PasswordChanged', passwordSlot],
    ['KitChanged', recoverySlot],
  ] as const) {
    const slot = slotOf(vault.slots)
    if (files.some(file => !sameSlot(slotOf(file.slots), slot) && slot.contents.length + slotOf(file.slots).contents.length > 0)) {
      reports.push([
        name,
        hex(slot.deviceId),
        slot.tick / 65_536n,
      ])
    }
  }
}

export function joinVault(vaultId: Uint8Array, files: StoredFile[], listed: Uint8Array[] | null, credential: KeySource, device: NewDevice, code?: PairingCode): Created {
  checkDeviceName(device) // 1
  const found = findKey(vaultId, files, credential, code?.slots)
  return create(vaultId, found, files, listed, credential, device, code, false)
}

export function restoreBackup(backup: Uint8Array, credential: KeySource, device: NewDevice): Created {
  const { header, vaultKey } = openFile(backup, credential)
  check(header.minReader === 1, 'ReadOnly')
  checkDeviceName(device)
  const opened = 'vaultKey' in credential
    ? undefined
    : slotFor(credential, header.slotList)
  return create(header.vaultId, { vaultKey, opened }, [
    { deviceId: header.deviceId, file: backup },
  ], null, credential, device, undefined, true)
}
