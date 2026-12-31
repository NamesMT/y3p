// merging.md, sections 7 and 8: a round, and large removals.

import type { CborMap, Value } from './cbor.ts'
import type { KnownFile, Upload } from './clock.ts'
import type { ErrorName } from './errors.ts'
import type { Entries, Records } from './merge.ts'
import type { Slot } from './slots.ts'
import type { Vault, VaultFile } from './vault.ts'
import { compare, equal, FORMAT_VERSION, hex, readNumber } from './bytes.ts'
import { compareValues, encode } from './cbor.ts'
import { knownFiles, noteTime, raiseClock } from './clock.ts'
import { addOwnRecord, newStamp, passwordSlot, recoverySlot } from './edit.ts'
import { check, VaultError } from './errors.ts'
import { compareStamps, greaterNumber, joinPairs, joinRecords } from './fields.ts'
import { checkStoredSize, readHeader } from './file.ts'
import { joinSlots, mergeShared } from './merge.ts'
import { splitShared } from './split.ts'
import { addStamp, addUpload, checkSize, copyOf, devicesOf, digestOf, entriesOf, erasedOf, included, isVisible, lookUp, MAX_UPLOAD_BYTES, ownUploads, readVaultFile, shortOf, valueOf, wasRemoved, withPair } from './vault.ts'

export type Report = [name: string, ...details: (string | bigint)[]]

/** A file from storage, under the device id where it was. */
export interface StoredFile {
  deviceId: Uint8Array
  file: Uint8Array
}

/** `keep` is "Keep them". `trashed`: how the entry was last shown. */
export interface Answered {
  id: Uint8Array
  shown: 'trashed' | 'erased'
  keep: boolean
}

export interface RoundInput {
  files: StoredFile[]
  /** Storage's list of files, or `null` if it is not known. */
  listed: Uint8Array[] | null
  /** For a split. */
  newId: Uint8Array
  answered: Answered[]
  /** Removed devices whose files the user wants merged. */
  wanted: Uint8Array[]
  /** Key 5 of the pairing code, when joining. */
  codeFiles?: [Uint8Array, bigint, Uint8Array][]
  /** A backup is remembered with sequence 0, and can be larger than a file from storage. */
  isBackup?: boolean
  isJoining?: boolean
}

export interface Question {
  id: Uint8Array
  shown: 'trashed' | 'erased'
}

export interface RoundResult {
  state: 'complete' | 'waits' | 'removed' | 'refused'
  error?: ErrorName
  vault: Vault
  reports: Report[]
  questions: Question[]
  /** The remaining files, for joining. */
  files: VaultFile[]
  /** These, and those that step 3 dropped. */
  genuine: VaultFile[]
}

const isIn = (list: Uint8Array[], id: Uint8Array): boolean => list.some(other => equal(other, id))

type MarkValue = [sequence: bigint, short: Uint8Array, date: bigint]
interface RemovalMark {
  device: Uint8Array
  value: MarkValue
  file?: VaultFile
}

function removalMarks(shared: CborMap, file?: VaultFile): RemovalMark[] {
  return devicesOf(shared).flatMap(([device, record]) => {
    const field = record.get(4n) as [bigint, MarkValue] | undefined
    return field
      ? [
          { device, value: field[1], file },
        ]
      : []
  })
}

const isRemovedIn = (shared: CborMap, device: Uint8Array): boolean => lookUp(devicesOf(shared), device)?.has(4n) ?? false

/** The contents without the marks that are ignored. */
function withoutMarks(shared: CborMap, ignored: Uint8Array[]): CborMap {
  const devices: Records = devicesOf(shared).map(([id, record]) => {
    if (!isIn(ignored, id))
      return [id, record]
    const rest = new Map(record)
    rest.delete(4n)
    return [id, rest]
  })
  return new Map(shared).set(2n, devices)
}

/** Step 3: the files that are left, the marks that were taken, and those of each file that are ignored. */
function applyMarks(vault: Vault, files: VaultFile[], wanted: Uint8Array[]) {
  const matches = ({ device, value: [sequence] }: RemovalMark, file: VaultFile): boolean =>
    !equal(file.deviceId, vault.deviceId) && equal(file.deviceId, device) && file.sequence > sequence
  const ignored = new Map<VaultFile, Uint8Array[]>(files.map(file => [file, []]))
  const marks = removalMarks(vault.shared).concat(files.flatMap(file => removalMarks(file.shared, file).filter(({ device }) => {
    const isOwn = equal(device, file.deviceId)
    if (isOwn)
      ignored.get(file)!.push(device)
    return !isOwn
  })))
  marks.sort((a, b) => Number(a.value[2] - b.value[2]) || compare(a.device, b.device) || compareValues(a.value, b.value)) // 1
  const taken: RemovalMark[] = []
  for (const mark of marks) { // 2
    if (mark.file && taken.some(other => matches(other, mark.file!)))
      ignored.get(mark.file)!.push(mark.device)
    else
      taken.push(mark)
  }
  const dropped = files.filter(file => !isIn(wanted, file.deviceId) && taken.some(mark => matches(mark, file))) // 3
  return {
    taken,
    dropped,
    ignored,
    remaining: files.filter(file => !dropped.includes(file)),
  }
}

// Remembering files

const isBackupRecord = ([, sequence]: KnownFile): boolean => sequence === 0n
const hasShort = (uploads: Upload[], short: Uint8Array): boolean => uploads.some(([, other]) => equal(other, short))

function remember(notes: CborMap, ownId: Uint8Array, [device, sequence, short, date, uploads]: KnownFile): void {
  if (equal(device, ownId)) // 1
    return
  const isBackup = sequence === 0n
  let known = knownFiles(notes)
  const same = (record: KnownFile): boolean => equal(record[0], device)
  if (known.some(record => same(record) && hasShort(record[4], short) && (isBackup || !isBackupRecord(record)))) // 2
    return
  known = known.filter(record => !(same(record) && hasShort(uploads, record[2]) && (!isBackup || isBackupRecord(record)))) // 3
  const old = known.find(record => same(record) && equal(record[2], short)) // 4
  if (!old || (isBackupRecord(old) && !isBackup)) {
    known = known.filter(record => record !== old)
    known.push([
      device,
      sequence,
      short,
      date,
      uploads.slice(-20),
    ])
    known.sort((a, b) => compare(a[0], b[0]) || compare(a[2], b[2]))
  }
  notes.set(2n, known)
}

function rememberFile(notes: CborMap, ownId: Uint8Array, file: VaultFile, isOwnFile: boolean, isBackup: boolean): void {
  if (!isOwnFile) {
    remember(notes, ownId, [
      file.deviceId,
      isBackup ? 0n : file.sequence,
      shortOf(file.fingerprint),
      file.notes.get(4n) as bigint,
      ownUploads(file.notes),
    ])
  }
  for (const record of knownFiles(file.notes))
    remember(notes, ownId, record)
}

// Copied devices

interface Claim {
  sequence: bigint
  short: Uint8Array
  uploads: Upload[]
}

/** The `common` of a split, or `undefined` if this device was not copied. */
function findCopy(before: Vault, vault: Vault, files: VaultFile[]): bigint | undefined {
  const isOwn = (file: VaultFile): boolean => equal(file.deviceId, vault.deviceId)
  const ownRecords = (file: VaultFile): KnownFile[] => knownFiles(file.notes).filter(([device]) => equal(device, vault.deviceId))

  const { saved } = vault
  const hasLeft = saved && files.some(file => isOwn(file)
    ? equal(file.fingerprint, saved.fingerprint)
    : ownRecords(file).some(([, sequence, short]) => equal(short, shortOf(saved.fingerprint)) && (sequence === saved.sequence || sequence === 0n)))
  if (hasLeft)
    addUpload(vault.notes, saved)

  const uploads = ownUploads(vault.notes)
  const isOld = (age: bigint): boolean => uploads.length >= 1000 && age < uploads[0]![0]
  const claims = files.flatMap((file): Claim[] => {
    if (isOwn(file)) {
      const claim = {
        sequence: file.sequence,
        short: shortOf(file.fingerprint),
        uploads: ownUploads(file.notes),
      }
      return isOld(file.sequence) && changesNothing(before, file)
        ? []
        : [claim]
    }
    return ownRecords(file)
      .filter(([, sequence, , , list]) => !isOld(sequence || (list.at(-1)?.[0] ?? 0n)))
      .map(([, sequence, short, , uploads]) => ({ sequence, short, uploads }))
  }).filter(({ short }) => !hasShort(uploads, short))

  const joined = new Map<string, Claim>()
  for (const claim of claims) {
    const other = joined.get(hex(claim.short))
    joined.set(hex(claim.short), other
      ? {
          ...claim,
          sequence: greaterNumber(claim.sequence, other.sequence),
          uploads: claim.uploads.concat(other.uploads),
        }
      : claim)
  }
  const all = [
    ...joined.values(),
  ]
  const follows = (claim: Claim, other: Claim): boolean => other.sequence < claim.sequence && hasShort(claim.uploads, other.short)
  const line = (claim: Claim): Set<Claim> => {
    const found = new Set([claim])
    for (const one of found)
      all.filter(other => follows(one, other)).forEach(other => found.add(other))
    return found
  }
  const commons = all.filter(claim => !all.some(other => follows(other, claim))).map((claim) => {
    const list = [
      ...line(claim),
    ].flatMap(({ uploads }) => uploads)
    return uploads.filter(([, short]) => hasShort(list, short)).map(([, , tick]) => tick).reduce(greaterNumber, 0n)
  })
  return commons.length > 0
    ? commons.reduce((a, b) => a < b
        ? a
        : b)
    : undefined
}

function changesNothing(vault: Vault, file: VaultFile): boolean {
  const merged = {
    shared: mergeShared(vault.shared, file.shared),
    slots: joinSlots(vault.slots, file.slots),
  }
  return equal(digestOf(merged), digestOf(vault))
}

function split(vault: Vault, common: bigint, newId: Uint8Array): void {
  const old = vault.deviceId
  const name = valueOf(lookUp(devicesOf(vault.shared), old)?.get(1n))
  vault.shared = splitShared(vault.shared, old, newId, common) // 1
  vault.deviceId = newId // 2
  vault.next = 1n
  vault.notes.set(1n, [])
  vault.notes.delete(7n)
  addOwnRecord(vault, name) // 3
}

// Large removals

function findRemovals(before: Entries, after: CborMap): Question[] {
  return before.flatMap(([id, entry]): Question[] => {
    if (!isVisible(entry))
      return []
    const there = lookUp(entriesOf(after), id)
    if (there) {
      return isVisible(there)
        ? []
        : [
            { id, shown: 'trashed' },
          ]
    }
    return [
      { id, shown: 'erased' },
    ]
  })
}

function openQuestions(before: Entries, removals: Question[], answered: Answered[]): Question[] {
  const visible = before.filter(([, entry]) => isVisible(entry)).length
  const isLarge = removals.length >= 10 && removals.length * 4 > visible
  const last = (id: Uint8Array): Answered | undefined => answered.findLast(answer => equal(answer.id, id))
  const wasWorse = ({ id, shown }: Question): boolean => shown === 'erased' && last(id)?.shown === 'trashed'
  const isOpen = (removal: Question): boolean => !last(removal.id) || wasWorse(removal)
  const open = removals.filter(isOpen)
  return isLarge || removals.some(wasWorse)
    ? open
    : []
}

function keepEntries(vault: Vault, before: Entries, removals: Question[], answered: Answered[]): void {
  for (const { id, shown } of removals) {
    if (!answered.findLast(answer => equal(answer.id, id))?.keep)
      continue
    const { shared } = vault
    const entry = lookUp(shown === 'erased'
      ? before
      : entriesOf(shared), id)!
    shared.set(3n, withPair(entriesOf(shared), id, new Map(entry).set(2n, addStamp(included(entry), newStamp(vault)))))
  }
}

// Reports

const dateOf = ({ tick }: Slot): bigint => tick / 65_536n
function isOtherSlot(a: Slot, b: Slot): boolean {
  return compareStamps([a.tick, a.deviceId], [b.tick, b.deviceId]) !== 0 || !equal(a.contents, b.contents)
}

function reportChanges(before: Vault, after: Vault): Report[] {
  const reports: Report[] = []
  const [password, kit] = [
    passwordSlot(after.slots),
    recoverySlot(after.slots),
  ]
  const oldPassword = passwordSlot(before.slots)
  if (isOtherSlot(password, oldPassword) && password.contents.length + oldPassword.contents.length > 0) {
    reports.push([
      'PasswordChanged',
      hex(password.deviceId),
      dateOf(password),
    ])
  }
  const oldKit = recoverySlot(before.slots)
  if (isOtherSlot(kit, oldKit) && kit.contents.length + oldKit.contents.length > 0) {
    reports.push([
      'KitChanged',
      hex(kit.deviceId),
      dateOf(kit),
    ])
  }
  for (const [id] of entriesOf(after.shared)) {
    if (!lookUp(entriesOf(before.shared), id) && lookUp(erasedOf(after.shared), id)) {
      reports.push([
        'EntryCameBack',
        hex(id),
      ])
    }
  }
  return reports
}

type Known = [Uint8Array, bigint, Uint8Array]

function filesIn(notes: CborMap): Known[] {
  return knownFiles(notes).filter(record => !isBackupRecord(record)).map(([device, sequence, short]) => [device, sequence, short])
}

/** Reading one file from storage: the report if it fails. */
function openStored(vault: Vault, { deviceId, file }: StoredFile, isBackup: boolean): VaultFile | Report {
  try {
    if (!isBackup)
      checkStoredSize(file)
    return readVaultFile(file, vault.vaultKey, { vaultId: vault.vaultId, deviceId })
  }
  catch (error) {
    if (!(error instanceof VaultError))
      throw error
    return [
      failureOf(file, error, isBackup),
      hex(deviceId),
    ]
  }
}

/** The report for a file that cannot be read. */
export function failureOf(file: Uint8Array, { code }: VaultError, isBackup: boolean): 'NotRecognised' | 'NeedsNewerVersion' | 'Unreadable' {
  // Another format version or object type is known by the first 7 bytes, and a file that a later
  // version can have made by its size. Nothing is proven by it.
  const isOther = file.length >= 6
    && (readNumber(file.slice(4, 6)) !== FORMAT_VERSION || (file.length >= 7 && file[6] !== 1))
  if (hex(file.slice(0, 4)) === '59335056' && (isOther || (!isBackup && file.length > MAX_UPLOAD_BYTES)))
    return 'NotRecognised'
  return code === 'NeedsNewerVersion'
    ? code
    : 'Unreadable'
}

export function runRound(start: Vault, input: RoundInput): RoundResult {
  check(!start.isReadOnly, 'ReadOnly')
  const ids = input.files.map(({ deviceId }) => hex(deviceId))
  check(new Set(ids).size === ids.length, 'InvalidValue')

  const reports: Report[] = []
  const own = start.deviceId
  // What stays of a round that is not complete.
  const left = copyOf(start)
  const end = (state: RoundResult['state'], more: Partial<RoundResult> = {}): RoundResult =>
    ({
      state,
      vault: left,
      reports,
      questions: [],
      files: [],
      genuine: [],
      ...more,
    })

  if (wasRemoved(start)) { // 1
    reports.push(['RemovedHere'])
    return end('removed')
  }

  const opened: VaultFile[] = [] // 2
  let ownReport: string | undefined
  for (const stored of input.files) {
    const result = openStored(start, stored, input.isBackup ?? false)
    if (!Array.isArray(result)) {
      opened.push(result)
      continue
    }
    reports.push(result)
    if (equal(stored.deviceId, own))
      ownReport = result[0]
  }

  const { taken, dropped, ignored, remaining } = applyMarks(start, opened, input.wanted) // 3
  if (taken.some(({ device }) => equal(device, own))) { // 4
    reports.push(['RemovedHere'])
    return end('removed', {
      vault: { ...start, isRemoved: true },
    })
  }

  try {
    const vault = copyOf(start)
    for (const { device, value } of taken) {
      const field = new Map<bigint, Value>([
        [
          4n,
          [2n, value],
        ],
      ])
      vault.shared.set(2n, joinPairs(devicesOf(vault.shared), [
        [device, field],
      ], joinRecords))
    }

    const common = findCopy(start, vault, remaining) // 5
    left.notes.set(1n, vault.notes.get(1n)!)
    if (common !== undefined) {
      left.notes.delete(7n)
      split(vault, common, input.newId)
    }

    const others = remaining.filter(file => !equal(file.deviceId, own)) // 6
    const known = [
      start.notes,
      ...remaining.map(file => file.notes),
    ].flatMap(filesIn).concat(input.codeFiles ?? [])
    for (const file of others) {
      const same = known.filter(([device]) => equal(device, file.deviceId))
      if (same.some(([, sequence]) => sequence > file.sequence) && !isRemovedIn(vault.shared, file.deviceId)) {
        reports.push([
          'OlderThanKnown',
          hex(file.deviceId),
        ])
      }
      else if (same.some(([, sequence, short]) => sequence === file.sequence && !equal(short, shortOf(file.fingerprint)))) {
        reports.push([
          'DifferentThanKnown',
          hex(file.deviceId),
        ])
      }
    }

    const ownFile = remaining.find(file => equal(file.deviceId, own))
    if (common === undefined) { // 7
      checkOwnFile(vault, ownFile, ownReport, input.listed, reports)
      if (vault.notes.has(7n))
        left.notes.set(7n, vault.notes.get(7n)!)
      else
        left.notes.delete(7n)
      left.finished = vault.finished
    }

    const before = {
      ...vault,
      shared: new Map(vault.shared),
    } // 8
    const inOrder = [
      ...ownFile
        ? [ownFile]
        : [],
      ...others.sort((a, b) => compare(a.deviceId, b.deviceId)),
    ]
    for (const file of inOrder) {
      const shared = withoutMarks(file.shared, ignored.get(file)!)
      vault.shared = mergeShared(vault.shared, shared)
      vault.slots = joinSlots(vault.slots, file.slots)
      raiseClock(vault.notes, file.notes, shared, file.slots)
      rememberFile(vault.notes, vault.deviceId, file, file === ownFile && common === undefined, input.isBackup ?? false)
      if (file.notes.has(6n)) {
        reports.push([
          'Moved',
          hex(file.deviceId),
          ...file.notes.get(6n) as [bigint, bigint],
        ])
      }
    }
    if (input.listed) {
      const names = new Set(known.map(([device]) => hex(device)))
      for (const name of names) {
        const device = known.find(([device]) => hex(device) === name)![0]
        if (!equal(device, own) && !isIn(input.listed, device) && !isRemovedIn(vault.shared, device))
          reports.push(['Missing', name])
      }
    }
    for (const file of dropped) {
      const short = shortOf(file.fingerprint)
      const isKnown = knownFiles(vault.notes).some(([device, , other, , uploads]) =>
        equal(device, file.deviceId) && (equal(other, short) || hasShort(uploads, short)))
      if (!isKnown) {
        reports.push([
          'RemovedDeviceChanged',
          hex(file.deviceId),
        ])
      }
    }

    noteTime(vault.notes, vault.clock)
    checkSize(vault) // 9

    const visible = entriesOf(before.shared) // 10
    const removals = findRemovals(visible, vault.shared)
    const questions = openQuestions(visible, removals, input.answered)
    if (questions.length > 0)
      return end('waits', { questions })
    keepEntries(vault, visible, removals, input.answered)
    checkSize(vault)

    if (common !== undefined) {
      reports.push([
        'BecameNewDevice',
        hex(own),
        hex(vault.deviceId),
      ])
    }
    if (!input.isJoining)
      reports.push(...reportChanges(start, vault))
    return end('complete', { vault, files: inOrder, genuine: opened })
  }
  catch (error) {
    if (!(error instanceof VaultError))
      throw error
    return end('refused', { error: error.code })
  }
}

/** Step 7. */
function checkOwnFile(vault: Vault, file: VaultFile | undefined, report: string | undefined, listed: Uint8Array[] | null, reports: Report[]): void {
  const { notes } = vault
  const last = notes.get(7n) as [bigint, Uint8Array] | undefined
  if (listed && !isIn(listed, vault.deviceId)) {
    if (last) {
      reports.push([
        'Missing',
        hex(vault.deviceId),
      ])
    }
    notes.delete(7n)
  }
  else if (report === 'Unreadable') {
    notes.delete(7n)
  }
  else if (file?.notes.has(6n)) {
    notes.delete(7n)
  }
  else if (file) {
    const uploads = ownUploads(notes)
    const arrived = [
      uploads.at(-1),
      uploads.find(([sequence]) => sequence === last?.[0]),
    ]
      .some(upload => upload && equal(upload[1], shortOf(file.fingerprint)))
    if (arrived) {
      notes.set(7n, [
        file.sequence,
        digestOf(file),
      ])
      if (vault.finished)
        vault.finished = { ...vault.finished, repeats: 0 }
      return
    }
    if (last && last[0] > file.sequence)
      reports.push(['StorageWentBack'])
    notes.delete(7n)
  }
}

/** "Which files are still old": whether a file has another password or kit than the vault. */
export function oldSlots(vault: Vault, file: Uint8Array): { password: boolean, kit: boolean } {
  const { vaultId, slotList } = readHeader(file)
  check(equal(vaultId, vault.vaultId), 'WrongPlace')
  const isOld = (slot: Slot, now: Slot): boolean => slot.contents.length > 0 && isOtherSlot(slot, now)
  return {
    password: isOld(passwordSlot(slotList), passwordSlot(vault.slots)),
    kit: isOld(recoverySlot(slotList), recoverySlot(vault.slots)),
  }
}

/** Whether the client saves a new file after an edit or a round. */
export function needsSaving(before: Vault, after: Vault): boolean {
  if (after.saved?.notes.has(6n)) // Section 14: the next file is without the notice, also if nothing else changed.
    return true
  const relevant = (vault: Vault): string => {
    const notes = new Map(vault.notes)
    notes.delete(4n)
    return hex(encode(notes))
  }
  return !equal(digestOf(before), digestOf(after)) || relevant(before) !== relevant(after)
}
