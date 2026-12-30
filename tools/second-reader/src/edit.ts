// merging.md, section 6: edits.

import type { CborMap, Value } from './cbor.ts'
import type { Item, Version } from './fields.ts'
import type { Trash } from './merge.ts'
import type { List, Stamp } from './shapes.ts'
import type { Credential, Slot } from './slots.ts'
import type { Vault } from './vault.ts'
import { isEntryValue } from './body.ts'
import { equal, hex, utf8 } from './bytes.ts'
import { compareValues, encode } from './cbor.ts'
import { knownFiles, nextTick, noteTime, trashDate } from './clock.ts'
import { secretKeyOf, sha256 } from './crypto.ts'
import { check } from './errors.ts'
import { compareStamps, covers, joinByKey, joinFields, joinLists, readHistory } from './fields.ts'
import { randomSymbols } from './kit.ts'
import { joinTrash } from './merge.ts'
import { nfkc } from './nfkc.ts'
import { emptyRecoverySlot, isLaterPassword, makeSlot, slotKey } from './slots.ts'
import { addStamp, checkSize, checkTakesEdits, copyOf, devicesOf, entriesOf, erasedOf, included, isInTrash, lookUp, recordOf, withoutId, withPair } from './vault.ts'

const WEBSITES = 10n
const KEPT_REPLACED = 10
const MAX_WEBSITES = 100
const MAX_IMPORT_BYTES = 3_145_728

/** The fields that can be edited, by entry type. */
const FIELDS = new Map([
  [
    1n,
    [1n, 2n, 3n, 4n, 5n, 6n, WEBSITES],
  ],
  [
    2n,
    [1n, 2n, 3n, 4n, 5n, 7n, WEBSITES],
  ],
  [
    3n,
    [1n, 2n, 3n, 4n, 5n, 8n, 9n],
  ],
])
const CAN_BE_NULL = [2n, 3n, 4n, 9n]
const KIB = 1024
const LIMITS = new Map([
  [1n, KIB],
  [2n, KIB],
  [3n, 64],
  [5n, 64 * KIB],
  [7n, 4 * KIB],
  [8n, 64 * KIB],
])
const MAX_ADDRESS = 2 * KIB

export const isHistory = (field: bigint): boolean => field >= 5n && field <= 8n
export const hasField = (type: bigint, field: bigint): boolean => FIELDS.get(type)?.includes(field) ?? false
/** Also a one-time code beside a password, which no edit makes. */
export const canHave = (type: bigint, field: bigint): boolean => hasField(type, field) || (type === 2n && field === 6n)

/** One value that an edit writes, or the version whose value it takes. */
export type Change
  = | { field: bigint, value: Value }
    | { field: bigint, pick: Stamp }
    /** 0 or 1, or `null` to remove it. */
    | { address: string, value: Value }

function fieldOf(change: Change): bigint {
  return 'address' in change
    ? WEBSITES
    : change.field
}

const itemsOf = (record: CborMap): Item[] => ((record.get(WEBSITES) as Value[] | undefined)?.[1] ?? []) as Item[]
export function versionsOf(record: CborMap, field: bigint): Version[] {
  return ((record.get(field) as Value[] | undefined)?.[2] ?? []) as Version[]
}

function byteLength(value: Value): number {
  return typeof value === 'string'
    ? utf8(value).length
    : 0
}

function isAllowed(change: Change): boolean {
  if ('pick' in change)
    return true
  if (change.value === null)
    return 'address' in change || CAN_BE_NULL.includes(change.field)
  return isEntryValue(fieldOf(change), change.value)
}

function isTooLong(change: Change): boolean {
  if ('address' in change)
    return change.value !== null && byteLength(change.address) > MAX_ADDRESS
  return 'value' in change && byteLength(change.value) > (LIMITS.get(change.field) ?? Infinity)
}

/** Checks 3 to 6 for the values of one entry. */
function checkChanges(type: bigint, record: CborMap, changes: Change[], isNew: boolean): void {
  check(changes.every(change => ('pick' in change
    ? canHave
    : hasField)(type, fieldOf(change))), 'NotAllowedForType') // 3
  const items = itemsOf(record) // 4
  for (const change of changes) {
    if ('pick' in change)
      check(versionsOf(record, change.field).some(([stamp]) => compareStamps(stamp, change.pick) === 0), 'NotFound')
    else if ('address' in change && change.value === null)
      check(items.some(([key, , value]) => key === change.address && value !== null), 'NotFound')
  }
  const targets = changes.map(change => 'address' in change
    ? `10 ${change.address}`
    : `${change.field}`) // 5
  check(changes.length > 0 || isNew, 'InvalidValue')
  check(new Set(targets).size === targets.length && changes.every(isAllowed), 'InvalidValue')

  check(!changes.some(isTooLong), 'TooLarge') // 6
  const before = new Set(items.filter(([, , value]) => value !== null).map(([key]) => key as string))
  const after = new Set(before)
  for (const change of changes) {
    if ('address' in change && change.value === null)
      after.delete(change.address)
    else if ('address' in change)
      after.add(change.address)
  }
  check(after.isSubsetOf(before) || after.size <= MAX_WEBSITES, 'TooLarge')
}

function checkText(changes: Change[]): void {
  for (const change of changes) {
    const texts = [
      'address' in change
        ? change.address
        : '',
      'value' in change
        ? change.value
        : '',
    ]
    check(texts.every(text => typeof text !== 'string' || text.isWellFormed()), 'InvalidValue')
  }
}

function checkCanEdit(vault: Vault): void {
  checkTakesEdits(vault)
}

export function newStamp(vault: Vault): Stamp {
  return [
    nextTick(vault.notes, vault.clock),
    vault.deviceId,
  ]
}

/** `write(history, stamp, value)`. `open` has the stamps of what was not replaced before this edit. */
export function writeVersion(field: Value | undefined, stamp: Stamp, value: Value, open?: Stamp[], alsoSeen: Stamp[] = []): Value {
  const [, cleared, versions] = (field ?? [1n, [], []]) as [bigint, List, Version[]]
  let seen = versions.reduce((list, [at, , other]) => addStamp(joinLists(list, other), at), cleared)
  const kept = open ?? readHistory([1n, cleared, versions]).open.map(([at]) => at)
  for (const at of alsoSeen)
    seen = addStamp(seen, at)
  const all: Version[] = [
    ...versions,
    [stamp, value, seen],
  ]
  all.sort(([a], [b]) => compareStamps(a, b))
  const old = readHistory([1n, cleared, all]).replaced.reverse().slice(KEPT_REPLACED)
  return drop(old.filter(at => !kept.some(other => compareStamps(at, other) === 0)).reduce(addStamp, cleared), all)
}

function drop(cleared: List, versions: Version[]): Value {
  return [
    1n,
    cleared,
    versions.filter(([stamp]) => !covers(cleared, stamp)),
  ]
}

/** Puts a field into an entry, and the stamp into its included list. */
export function putField(entry: CborMap, number: bigint, field: Value, stamp: Stamp): CborMap {
  return new Map(entry)
    .set(3n, new Map(recordOf(entry)).set(number, field))
    .set(2n, addStamp(included(entry), stamp))
}

export function putWebsite(entry: CborMap, address: string, stamp: Stamp, value: Value): CborMap {
  const items = joinByKey(itemsOf(recordOf(entry)).filter(([key]) => key !== address), [
    [address, stamp, value] as Item,
  ], ([key]) => key, x => x)
  return putField(entry, WEBSITES, [3n, items], stamp)
}

function writeChanges(vault: Vault, entry: CborMap, changes: Change[]): CborMap {
  const inOrder = [...changes].sort((a, b) =>
    Number(fieldOf(a) - fieldOf(b))
    || compareValues('address' in a
      ? a.address
      : '', 'address' in b
      ? b.address
      : ''))
  return inOrder.reduce((entry, change) => {
    const stamp = newStamp(vault)
    if ('address' in change)
      return putWebsite(entry, change.address, stamp, change.value)
    const record = recordOf(entry)
    const value = 'pick' in change
      ? versionsOf(record, change.field).find(([at]) => compareStamps(at, change.pick) === 0)![1]
      : change.value
    return putField(entry, change.field, isHistory(change.field)
      ? writeVersion(record.get(change.field), stamp, value)
      : [0n, stamp, value], stamp)
  }, entry)
}

function emptyEntry(type: bigint): CborMap {
  return new Map<bigint, Value>([
    [1n, type],
    [2n, []],
    [
      3n,
      new Map(),
    ],
  ])
}

export function putEntry(vault: Vault, id: Uint8Array, entry: CborMap): void {
  vault.shared.set(3n, withPair(entriesOf(vault.shared), id, entry))
}

function changed(vault: Vault, change: (vault: Vault) => void): Vault {
  const copy = copyOf(vault)
  change(copy)
  noteTime(copy.notes, copy.clock)
  return copy
}

export interface NewEntry {
  type: bigint
  changes: Change[]
}

/** Checks 2 to 6 for a new entry. */
function checkNewEntry({ type, changes }: NewEntry): void {
  check(FIELDS.has(type), 'InvalidValue')
  checkChanges(type, new Map(), changes, true)
}

export function addEntry(vault: Vault, id: Uint8Array, entry: NewEntry): Vault {
  checkText(entry.changes)
  checkCanEdit(vault)
  checkNewEntry(entry)
  return changed(vault, (vault) => {
    putEntry(vault, id, writeChanges(vault, emptyEntry(entry.type), entry.changes))
  })
}

export function editEntry(vault: Vault, id: Uint8Array, changes: Change[]): Vault {
  checkText(changes)
  checkCanEdit(vault) // 1
  const entry = lookUp(entriesOf(vault.shared), id) // 2
  check(entry !== undefined && !isInTrash(entry), 'NotFound')
  checkChanges(entry.get(1n) as bigint, recordOf(entry), changes, false)
  return changed(vault, vault => putEntry(vault, id, writeChanges(vault, entry, changes)))
}

export function clearHistory(vault: Vault, id: Uint8Array, field: bigint): Vault {
  checkCanEdit(vault)
  const entry = lookUp(entriesOf(vault.shared), id)
  check(entry !== undefined && !isInTrash(entry), 'NotFound')
  check(canHave(entry.get(1n) as bigint, field) && isHistory(field), 'NotAllowedForType')
  const history = recordOf(entry).get(field)
  const replaced = history === undefined
    ? []
    : readHistory(history).replaced
  if (replaced.length === 0)
    return vault
  return changed(vault, (vault) => {
    const [, cleared, versions] = history as [bigint, List, Version[]]
    const result = drop(replaced.reduce(addStamp, cleared), versions)
    putEntry(vault, id, putField(entry, field, result, newStamp(vault)))
  })
}

export function trashEntry(vault: Vault, id: Uint8Array): Vault {
  checkCanEdit(vault)
  const entry = lookUp(entriesOf(vault.shared), id)
  check(entry !== undefined && !isInTrash(entry), 'NotFound')
  return changed(vault, (vault) => {
    const old = entry.get(4n) as Trash | undefined
    const trash: Trash = [
      trashDate(vault.notes, vault.clock),
      included(entry),
    ]
    putEntry(vault, id, new Map(entry).set(4n, old
      ? joinTrash(old, trash)
      : trash))
  })
}

function findTrashed(vault: Vault, id: Uint8Array): CborMap {
  checkCanEdit(vault)
  const entry = lookUp(entriesOf(vault.shared), id)
  check(entry !== undefined, 'NotFound')
  check(isInTrash(entry), 'NotAllowedForType')
  return entry
}

export function restored(vault: Vault, entry: CborMap): CborMap {
  return new Map(entry).set(2n, addStamp(included(entry), newStamp(vault)))
}

export function restoreEntry(vault: Vault, id: Uint8Array): Vault {
  const entry = findTrashed(vault, id)
  return changed(vault, vault => putEntry(vault, id, restored(vault, entry)))
}

export function eraseEntry(vault: Vault, id: Uint8Array): Vault {
  const entry = findTrashed(vault, id)
  return changed(vault, ({ shared }) => {
    shared.set(3n, withoutId(entriesOf(shared), id))
    const list = lookUp(erasedOf(shared), id) ?? []
    shared.set(4n, withPair(erasedOf(shared), id, joinLists(list, included(entry))))
  })
}

// Adding imported entries

export function addImported(vault: Vault, list: { id: Uint8Array, entry: NewEntry }[]): Vault {
  list.forEach(({ entry }) => checkText(entry.changes))
  checkCanEdit(vault)
  list.forEach(({ entry }) => checkNewEntry(entry))
  if (list.length === 0)
    return vault
  const result = list.reduce((vault, { id, entry }) => addEntry(vault, id, entry), vault)
  checkSize(result, MAX_IMPORT_BYTES)
  return result
}

export type Answer = 'same' | 'repeated' | 'same name' | 'no'

const trimmed = (text: string): string => text.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '')
const inLowerCase = (text: string): string => Array.from(text, char => char.toLowerCase()).join('')
const plain = (value: Value | undefined): string => inLowerCase(nfkc(trimmed((value ?? '') as string)))

interface Summary {
  type: bigint
  name: string
  account: string
  /** What "the same" compares, or `undefined` if there is no secret. */
  identity?: string
}

function summaryOf(type: bigint, single: (field: bigint) => Value | undefined, secret: (field: bigint) => Value | undefined, addresses: string[]): Summary {
  const [name, account] = [
    plain(single(1n)),
    plain(single(2n)),
  ]
  const value = secret(type + 5n)
  let parts: Value[] = []
  if (value !== undefined && value !== '') {
    parts = [type, value]
    if (type === 2n) {
      parts.push(account, addresses.sort(compareValues), addresses.length === 0
        ? name
        : '')
    }
  }
  return {
    type,
    name,
    account,
    identity: parts.length > 0
      ? hex(encode(parts))
      : undefined,
  }
}

function summaryOfEntry(entry: CborMap): Summary {
  const record = recordOf(entry)
  return summaryOf(
    entry.get(1n) as bigint,
    field => (record.get(field) as Value[] | undefined)?.[2],
    field => versionsOf(record, field).at(-1)?.[1],
    itemsOf(record).filter(([, , value]) => value !== null).map(([key]) => key as string),
  )
}

function summaryOfNew({ type, changes }: NewEntry): Summary {
  const valueOf = (field: bigint): Value | undefined =>
    (changes.find(change => 'field' in change && change.field === field) as { value: Value } | undefined)?.value
  return summaryOf(type, valueOf, valueOf, changes.flatMap(change => 'address' in change
    ? [change.address]
    : []))
}

export interface FoundImport {
  answer: Answer | { error: string }
  /** The entry of the vault, for "same" and "same name". */
  id?: Uint8Array
  /** The earlier entry of the list, for "repeated". */
  index?: number
}

/** Which entries of a list are there already. */
export function findImported(vault: Vault, list: NewEntry[], codeOf: (run: () => void) => string | undefined): FoundImport[] {
  checkCanEdit(vault)
  // One that is not in the trash comes first, then the smallest id.
  const here = entriesOf(vault.shared)
    .map(([id, entry]) => ({
      id,
      inTrash: isInTrash(entry),
      summary: summaryOfEntry(entry),
    }))
    .sort((a, b) => Number(a.inTrash) - Number(b.inTrash))
  const earlier: { index: number, identity?: string }[] = []
  return list.map((entry, index): FoundImport => {
    const error = codeOf(() => {
      checkText(entry.changes)
      checkNewEntry(entry)
    })
    if (error !== undefined) {
      return {
        answer: { error },
      }
    }
    const { type, name, account, identity } = summaryOfNew(entry)
    const same = here.find(({ summary }) => identity !== undefined && summary.identity === identity)
    const repeated = earlier.find(other => identity !== undefined && other.identity === identity)
    earlier.push({ index, identity })
    if (same)
      return { answer: 'same', id: same.id }
    if (repeated)
      return { answer: 'repeated', index: repeated.index }
    const named = here.find(({ summary }) => summary.type === type && summary.name === name && summary.account === account)
    return named
      ? { answer: 'same name', id: named.id }
      : { answer: 'no' }
  })
}

// Vault-wide edits

export function checkName(name: Value): void {
  check(typeof name === 'string', 'InvalidValue')
  check(utf8(name).length <= KIB, 'TooLarge')
}

function putSetting(vault: Vault, number: bigint, field: Value): void {
  vault.shared.set(1n, new Map(vault.shared.get(1n) as CborMap).set(number, field))
}

function putDeviceField(vault: Vault, id: Uint8Array, number: bigint, field: Value): void {
  const devices = devicesOf(vault.shared)
  vault.shared.set(2n, withPair(devices, id, new Map(lookUp(devices, id)).set(number, field)))
}

export function setVaultName(vault: Vault, name: string): Vault {
  check(name.isWellFormed(), 'InvalidValue')
  checkCanEdit(vault)
  checkName(name)
  return changed(vault, vault => putSetting(vault, 1n, [
    0n,
    newStamp(vault),
    name,
  ]))
}

export function setDeviceName(vault: Vault, name: string): Vault {
  check(name.isWellFormed(), 'InvalidValue')
  checkCanEdit(vault)
  checkName(name)
  return changed(vault, vault => putDeviceField(vault, vault.deviceId, 1n, [
    0n,
    newStamp(vault),
    name,
  ]))
}

export interface SlotRandom {
  setting?: number
  hashSalt?: Uint8Array
  slotSalt: Uint8Array
  nonce: Uint8Array
}

function putSlot(vault: Vault, slot: Slot): void {
  vault.slots = joinByKey(vault.slots, [slot], slotKey, (_, y) => y)
}

function putNewSlot(vault: Vault, credential: Credential, random: SlotRandom): void {
  const [tick, deviceId] = newStamp(vault)
  putSlot(vault, makeSlot(vault.vaultId, credential, vault.vaultKey, { ...random, tick, deviceId }).slot)
}

export function setPassword(vault: Vault, password: Uint8Array, random: SlotRandom): Vault {
  checkCanEdit(vault)
  const secretKey = secretKeyOf(vault.vaultKey, vault.vaultId)
  return changed(vault, vault => putNewSlot(vault, { password, secretKey }, random))
}

export interface NewKit {
  /** Of a normal kit. */
  recovery?: { code: Uint8Array, random: SlotRandom }
  /** 4 random bytes. */
  idRandom: Uint8Array
}

export const recoverySlot = (slots: Slot[]): Slot => slots.find(({ type }) => type === 2)!
export const passwordSlot = (slots: Slot[]): Slot => slots.find(({ type }) => type === 1)!

function putKit(vault: Vault, { recovery, idRandom }: NewKit): void {
  if (recovery)
    putNewSlot(vault, { recoveryCode: recovery.code }, recovery.random)
  else
    putSlot(vault, emptyRecoverySlot(...newStamp(vault)))
  const key = sha256(recoverySlot(vault.slots).contents)
  const items = ((vault.shared.get(1n) as CborMap).get(3n) as [bigint, Item[]] | undefined)?.[1] ?? []
  const item: Item = [
    key,
    newStamp(vault),
    [
      randomSymbols(idRandom),
      recovery ? 1n : 2n,
      vault.clock.now,
    ],
  ]
  putSetting(vault, 3n, [
    3n,
    joinByKey(items, [item], ([key]) => key, (_, y) => y),
  ])
}

export function makeKit(vault: Vault, kit: NewKit): Vault {
  checkCanEdit(vault)
  check(kit.recovery !== undefined || !isLaterPassword(passwordSlot(vault.slots)), 'NeedsNewerVersion')
  return changed(vault, vault => putKit(vault, kit))
}

/** format.md, section 8: the current kit, or `null`. */
export function currentKit(shared: CborMap, slots: Slot[]): Value {
  const key = sha256(recoverySlot(slots).contents)
  const items = ((shared.get(1n) as CborMap).get(3n) as [bigint, Item[]] | undefined)?.[1] ?? []
  return items.find(([other]) => equal(other as Uint8Array, key))?.[2] ?? null
}

/** The newest known file of a device in key 2 of the notes: its sequence and short fingerprint. */
export function newestKnown(notes: CborMap, device: Uint8Array): [bigint, Uint8Array] {
  const files = knownFiles(notes).filter(([id, sequence]) => equal(id, device) && sequence > 0n)
  files.sort((a, b) => Number(b[1] - a[1]) || compareValues(b[2], a[2]))
  return files[0]
    ? [files[0][1], files[0][2]]
    : [
        0n,
        new Uint8Array(8),
      ]
}

/** Steps 1, 3 and 4 of "Removing a device". The round of step 2 comes before. */
export function removeDevice(vault: Vault, device: Uint8Array): Vault {
  checkCanEdit(vault)
  check(!equal(device, vault.deviceId), 'NotAllowedForType')
  return changed(vault, (vault) => {
    const mark: Value = [
      2n,
      [
        ...newestKnown(vault.notes, device),
        vault.clock.now,
      ],
    ]
    const old = lookUp(devicesOf(vault.shared), device)?.get(4n)
    if (old === undefined)
      return putDeviceField(vault, device, 4n, mark)
    const [sequence, short] = (joinFields(old, mark) as Value[])[1] as Value[]
    const dates = [old, mark].map(field => ((field as Value[])[1] as Value[])[2] as bigint)
    putDeviceField(vault, device, 4n, [
      2n,
      [
        sequence!,
        short!,
        dates[0]! < dates[1]!
          ? dates[0]!
          : dates[1]!,
      ],
    ])
  })
}

/** The record of this device, one new tick each. */
export function addOwnRecord(vault: Vault, name: Value | undefined): void {
  if (name !== undefined) {
    putDeviceField(vault, vault.deviceId, 1n, [
      0n,
      newStamp(vault),
      name,
    ])
  }
  putDeviceField(vault, vault.deviceId, 2n, [
    0n,
    newStamp(vault),
    vault.clock.now,
  ])
  putDeviceField(vault, vault.deviceId, 3n, [
    0n,
    newStamp(vault),
    0x0001n,
  ])
}

export interface NewVault {
  vaultId: Uint8Array
  deviceId: Uint8Array
  vaultKey: Uint8Array
  name: string
  deviceName: string
  password: Uint8Array
  passwordRandom: SlotRandom
  kit?: NewKit
}

export function emptyShared(): CborMap {
  return new Map<bigint, Value>([
    [
      1n,
      new Map(),
    ],
    [2n, []],
    [3n, []],
    [4n, []],
  ])
}
export function emptyNotes(): CborMap {
  return new Map<bigint, Value>([
    [1n, []],
    [2n, []],
    [3n, 0n],
    [4n, 0n],
  ])
}

export function newVault(input: NewVault, clock: Vault['clock']): Vault {
  check(input.name.isWellFormed() && input.deviceName.isWellFormed(), 'InvalidValue')
  checkName(input.name)
  checkName(input.deviceName)
  const vault: Vault = {
    vaultId: input.vaultId,
    deviceId: input.deviceId,
    vaultKey: input.vaultKey,
    shared: emptyShared(),
    notes: emptyNotes(),
    slots: [],
    next: 1n,
    isReadOnly: false,
    isRemoved: false,
    clock,
  }
  return changed(vault, (vault) => {
    putSetting(vault, 1n, [
      0n,
      newStamp(vault),
      input.name,
    ])
    const secretKey = secretKeyOf(input.vaultKey, input.vaultId)
    putNewSlot(vault, { password: input.password, secretKey }, input.passwordRandom)
    if (input.kit)
      putKit(vault, input.kit)
    else
      putSlot(vault, emptyRecoverySlot(...newStamp(vault)))
    addOwnRecord(vault, input.deviceName)
  })
}
