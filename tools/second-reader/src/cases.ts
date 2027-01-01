// The areas about an open vault: vectors/README.md explains their fields, and README.md here
// what `seal` adds for the crossing test.

import type { Value } from './cbor.ts'
import type { Clock } from './clock.ts'
import type { Copy, FieldPick } from './compare.ts'
import type { Change, NewEntry, NewKit, SlotRandom } from './edit.ts'
import type { KeySource, PairingCode } from './join.ts'
import type { Fields, Json } from './json.ts'
import type { LockInput } from './lock.ts'
import type { Report, StoredFile } from './round.ts'
import type { Stamp } from './shapes.ts'
import type { Finished, Mark, Vault } from './vault.ts'
import { hex, unhex } from './bytes.ts'
import { encode } from './cbor.ts'
import { ceremony } from './ceremony.ts'
import { checkClock, looksWrong, nextTick } from './clock.ts'
import { bringBack, compareWith, hasUnknownOutsideEntries, lacks, markOf, readMark } from './compare.ts'
import { copyEntries } from './copy.ts'
import * as edits from './edit.ts'
import { VaultError } from './errors.ts'
import { PASSKEY, PASSKEY_INFO, RECOVERY_CODES } from './fields.ts'
import { openFile, writeFile } from './file.ts'
import { findKey, joinVault, restoreBackup } from './join.ts'
import { fromJson, joinParts, mapFromJson, toJson } from './json.ts'
import { entryLock, showVersions } from './lock.ts'
import { passwordBytes } from './nfkc.ts'
import { needsSaving, oldSlots, runRound } from './round.ts'
import { emptyRecoverySlot, PASSWORD_BYTES, writeSlots } from './slots.ts'
import * as uploads from './upload.ts'
import { addUpload, copyOf, openSaved, readVaultFile, sealVault } from './vault.ts'

// format.md, section 12. All files here are of this vault, unless they say otherwise.
const VAULT_ID = unhex('000102030405060708090a0b0c0d0e0f')
const VAULT_KEY = unhex('202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f')
const LOCK_KEY = unhex('404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f')
const ZERO_SALT = new Uint8Array(32)
const ZERO_NONCE = new Uint8Array(24)

const number = (value: string | undefined): bigint => BigInt(value ?? 0)
const ids = (list: string[]): Uint8Array[] => list.map(unhex)
const stamp = (json: Json): Stamp => fromJson(json) as Stamp

/** The slots of a file that names none. */
function smallSlots(): Uint8Array {
  const deviceId = new Uint8Array(8).fill(0xA1)
  const contents = new Uint8Array(PASSWORD_BYTES)
  contents[0] = 1
  return writeSlots([
    {
      type: 1,
      id: new Uint8Array(16),
      tick: 1n,
      deviceId,
      contents,
    },
    emptyRecoverySlot(1n, deviceId),
  ])
}

/** A file in parts, or its bytes. */
function fileOf(json: Fields): StoredFile {
  const { device_id: id, stored_as: place = id, file } = json
  if (file !== undefined) {
    return {
      deviceId: unhex(place),
      file: unhex(joinParts(file)),
    }
  }
  const { sequence, salt, shared, notes, min_reader: minReader = 1, slots, vault_id: vaultId, padding } = json
  const body = mapFromJson(shared)
  if (padding !== undefined) {
    (body.get(1n) as Map<bigint, any>).set(99n, [
      0n,
      [
        1n,
        new Uint8Array(8).fill(0xA1),
      ],
      'x'.repeat(padding),
    ])
  }
  body.set(5n, fromJson(notes))
  const fill = unhex(salt)[0]!
  return {
    deviceId: unhex(place),
    file: writeFile({
      vaultId: vaultId === undefined
        ? VAULT_ID
        : unhex(vaultId),
      deviceId: unhex(id),
      sequence: number(sequence),
      minReader,
      fileSalt: new Uint8Array(32).fill(fill),
      nonce: new Uint8Array(24).fill(fill),
      slots: slots === undefined
        ? smallSlots()
        : unhex(joinParts(slots)),
    }, VAULT_KEY, encode(body)),
  }
}

function clockOf(input: Fields): (notes: Vault['notes']) => Clock {
  const check = {
    now: number(input.time_ms),
    storageTime: input.storage_ms === undefined
      ? undefined
      : number(input.storage_ms),
  }
  const isWrong = input.clock_wrong === true
  return (notes) => {
    const clock = checkClock(check, notes)
    return { ...clock, looksWrong: clock.looksWrong || isWrong }
  }
}

/** What the device saves after a step, in the form of `input.vault`. `file` only if it is another one. */
function savedAfter(input: Fields, after: Vault, isNew: boolean, mark = input.vault?.mark ?? 'none'): Fields {
  if (input.seal === undefined)
    return {}
  const random = unhex(input.seal)
  const saved: Fields = {
    device_id: hex(after.deviceId),
    mark: isNew ? 'none' : mark,
    removed: after.isRemoved,
    last_finished: after.finished
      ? finishedJson(after.finished)
      : null,
  }
  if (isNew)
    saved.file = hex(sealVault(after, random.slice(0, 32), random.slice(32)))
  return { saved }
}

function finishedJson({ digest, clock, repeats }: Finished): Fields {
  return {
    content_digest: hex(digest),
    time_ms: clock.toString(),
    repeats,
  }
}

function open(input: Fields, json: Fields = input.vault): Vault {
  const { file } = fileOf(json)
  const { header } = openFile(file, { vaultKey: VAULT_KEY })
  const isReadOnly = header.minReader > 1
  const opened = isReadOnly
    ? readVaultFile(fileOf({ ...json, min_reader: 1 }).file, VAULT_KEY)
    : readVaultFile(file, VAULT_KEY)
  const vault = openSaved(opened, VAULT_KEY, (json.mark ?? 'none') as Mark, clockOf(input))
  const last = json.last_finished
  return {
    ...vault,
    isReadOnly,
    isRemoved: json.removed === true,
    finished: last && {
      digest: unhex(last.content_digest),
      clock: number(last.time_ms),
      repeats: last.repeats,
    },
  }
}

const slotsOf = (vault: Vault): string => hex(writeSlots(vault.slots))

/** What is not the same any more. */
function changes(before: Vault, after: Vault): Fields {
  const results: Fields = {}
  const put = (name: string, valueOf: (vault: Vault) => Json): void => {
    const value = valueOf(after)
    if (JSON.stringify(valueOf(before)) !== JSON.stringify(value))
      results[name] = value
  }
  put('device_id', vault => hex(vault.deviceId))
  put('shared', vault => toJson(vault.shared))
  put('notes', vault => toJson(vault.notes))
  put('slots', slotsOf)
  return results
}

export function clockCase(input: Fields): Fields {
  if ('last_tick' in input) {
    const notes = new Map([
      [
        3n,
        number(input.last_tick),
      ],
    ])
    const tick = nextTick(notes, {
      now: number(input.time_ms),
      looksWrong: input.clock_wrong === true,
    })
    return {
      tick: tick.toString(),
    }
  }
  if ('latest_dates' in input) {
    const records = input.latest_dates.map((date: string) => [
      null,
      null,
      null,
      number(date),
      [],
    ])
    const right = input.last_right
    return {
      clock_wrong: looksWrong({
        now: number(input.time_ms),
        storageTime: input.storage_ms === undefined
          ? undefined
          : number(input.storage_ms),
        lastRight: right && {
          clock: number(right.time_ms),
          passed: number(right.passed_ms),
        },
      }, new Map([
        [2n, records],
      ])),
    }
  }
  const { notes, clock } = open(input)
  return {
    notes: toJson(notes),
    clock_wrong: clock.looksWrong,
  }
}

// Edits

const isText = (value: Json): boolean => typeof value === 'object' && value !== null && !Array.isArray(value)

/**
 * A passkey is written into two fields: its first four parts are the same in both.
 * So are recovery codes: the list, and a mark for each that was used.
 */
function changesOf(json: Fields): Change[] {
  if (json.used_code !== undefined) {
    return [
      {
        usedCode: fromJson(json.used_code) as Uint8Array,
      },
    ]
  }
  if (json.codes !== undefined) {
    const codes = fromJson(json.codes) as [Uint8Array, string, boolean][]
    return [
      {
        field: RECOVERY_CODES,
        value: codes.length === 0
          ? ''
          : codes.map(([id, text]) => [id, text]),
      },
      ...codes.filter(([, , isUsed]) => isUsed).map(([usedCode]) => ({ usedCode })),
    ]
  }
  if (json.passkey === undefined) {
    return [
      changeOf(json),
    ]
  }
  const parts = fromJson(json.passkey) as Value[]
  return [
    {
      field: PASSKEY,
      value: parts.slice(0, 7),
    },
    {
      field: PASSKEY_INFO,
      value: parts.slice(0, 4).concat(parts.slice(7)),
    },
  ]
}

function changeOf({ field, address, value }: Fields): Change {
  const written = isText(value)
    ? joinParts(value)
    : fromJson(value)
  return address === undefined
    ? {
        field: BigInt(field),
        value: written,
      }
    : {
        address: joinParts(address),
        value: written,
      }
}

function newEntry({ type, changes }: Fields): NewEntry {
  return {
    type: BigInt(type),
    changes: changes.flatMap(changesOf),
  }
}

function slotRandom(json: Fields): SlotRandom {
  return {
    setting: json.setting,
    hashSalt: json.hash_salt && unhex(json.hash_salt),
    slotSalt: unhex(json.slot_salt),
    nonce: unhex(json.nonce),
  }
}

function kitOf(json: Fields): NewKit {
  return {
    recovery: json.type === 1
      ? {
          code: unhex(json.recovery_code),
          random: {
            ...slotRandom(json),
            setting: undefined,
          },
        }
      : undefined,
    idRandom: unhex(json.random),
  }
}

function errorOf(run: () => void): string | undefined {
  try {
    run()
    return undefined
  }
  catch (error) {
    if (error instanceof VaultError)
      return error.code
    throw error
  }
}

function withLock(run: (input: Fields, lock: LockInput) => Fields) {
  return (input: Fields): Fields => {
    const nonces: string[] = input.nonces ?? []
    let used = 0
    const lock: LockInput = {
      lockKey: input.lock_key && unhex(input.lock_key),
      nonce: () => {
        const next = nonces[used++]
        if (next === undefined)
          throw new VaultError('RandomFailed')
        return unhex(next)
      },
    }
    const checkUsed = () => {
      if (used < nonces.length && input.spare_nonces !== true)
        throw new Error('Unused nonces')
    }
    try {
      return run(input, lock)
    }
    finally {
      checkUsed()
    }
  }
}

const actions: Record<string, (vault: Vault, argument: any, lock: LockInput) => Vault> = {
  lock: (vault, id, lock) => edits.editEntry(vault, unhex(id), 'lock', lock),
  unlock: (vault, id, lock) => edits.editEntry(vault, unhex(id), 'unlock', lock),
  add: (vault, json) => edits.addEntry(vault, unhex(json.id), newEntry(json)),
  import: (vault, list) => edits.addImported(vault, list.map((json: Fields) => ({
    id: unhex(json.id),
    entry: newEntry(json),
  }))),
  change: (vault, { id, changes }, lock) => edits.editEntry(vault, unhex(id), changes.flatMap(changesOf), lock),
  pick: (vault, { id, field, version }, lock) => edits.editEntry(vault, unhex(id), [
    {
      field: BigInt(field),
      pick: stamp(version),
    },
  ], lock),
  clear: (vault, { id, field }) => edits.clearHistory(vault, unhex(id), BigInt(field)),
  trash: (vault, id) => edits.trashEntry(vault, unhex(id)),
  restore: (vault, id) => edits.restoreEntry(vault, unhex(id)),
  erase: (vault, id) => edits.eraseEntry(vault, unhex(id)),
  rename_vault: (vault, name) => edits.setVaultName(vault, joinParts(name)),
  rename_device: (vault, name) => edits.setDeviceName(vault, joinParts(name)),
  change_password: (vault, json, lock) => edits.setPassword(vault, passwordBytes(json.password), slotRandom(json), lock.lockKey ?? LOCK_KEY),
  new_kit: (vault, json, lock) => edits.makeKit(vault, kitOf(json), lock.lockKey ?? LOCK_KEY),
  remove_device: (vault, id) => edits.removeDevice(vault, unhex(id)),
}

function editCase(input: Fields, lock: LockInput): Fields {
  const [[action, argument]] = Object.entries<any>(input.do) as [[string, any]]
  if (action === 'new_vault') {
    const made = edits.newVault({
      vaultId: unhex(argument.vault_id),
      deviceId: unhex(argument.device_id),
      vaultKey: unhex(argument.vault_key),
      lockKey: unhex(argument.lock_key),
      name: argument.name,
      deviceName: argument.device_name,
      password: passwordBytes(argument.password),
      passwordRandom: slotRandom(argument),
      kit: argument.kit && kitOf(argument.kit),
    }, clockOf(input)(edits.emptyNotes()))
    return {
      shared: toJson(made.shared),
      notes: toJson(made.notes),
      slots: slotsOf(made),
    }
  }
  const vault = open(input)
  if (action === 'look_up_kit') {
    return {
      kit: toJson(edits.currentKit(vault.shared, vault.slots)),
    }
  }
  if (action === 'find') {
    return {
      found: edits.findImported(vault, argument.map(newEntry), errorOf).map(({ answer, id, index }) => {
        if (typeof answer === 'object')
          return answer
        return {
          'same': { same: id && hex(id) },
          'same name': { same_name: id && hex(id) },
          'repeated': { repeated: index },
          'no': 'no',
        }[answer]
      }),
    }
  }
  if (action === 'show') {
    const id = unhex(argument.id)
    const key = lock.lockKey && entryLock(lock.lockKey, vault.vaultId, id)
    return {
      versions: toJson(showVersions(vault.shared, id, BigInt(argument.field), key)),
    }
  }
  const after = actions[action]!(vault, argument, lock)
  return {
    ...changes(vault, after),
    ...savedAfter(input, after, needsSaving(vault, after)),
  }
}

// Rounds

function inOrder(reports: Report[]): Json {
  return reports
    .map(report => report.map(String))
    .sort((a, b) => JSON.stringify(a) < JSON.stringify(b)
      ? -1
      : 1)
}

export function roundCase(input: Fields): Fields {
  const vault = open(input)
  if ('old_slots' in input) {
    const { password, kit } = oldSlots(vault, fileOf(input.old_slots).file)
    return { old_password: password, old_kit: kit }
  }
  const { state, error, vault: after, reports, questions } = runRound(vault, {
    files: input.files.map(fileOf),
    listed: input.listed
      ? ids(input.listed)
      : null,
    newId: unhex(input.new_id ?? ''),
    answered: (input.answers ?? []).map(({ id, shown, keep }: Fields) => ({
      id: unhex(id),
      shown,
      keep,
    })),
    wanted: ids(input.wanted ?? []),
  })
  const before = vault.finished?.repeats
  const isState = before !== after.finished?.repeats || vault.isRemoved !== after.isRemoved
  const save = needsSaving(vault, after)
    ? 'file'
    : isState ? 'state' : 'nothing'
  const results: Fields = {
    outcome: state,
    reports: inOrder(reports),
    save,
    ...changes(vault, after),
    ...savedAfter(input, after, save === 'file'),
  }
  if (error)
    results.error = error
  if (questions.length > 0) {
    results.asked = questions.map(({ id, shown }) => [
      hex(id),
      shown,
    ])
  }
  if (save === 'state' && after.finished)
    results.repeats = after.finished.repeats
  return results
}

export function rememberCase(input: Fields): Fields {
  const { state, vault } = runRound(open(input), {
    files: input.files.map(fileOf),
    listed: null,
    newId: new Uint8Array(8),
    answered: [],
    wanted: [],
  })
  if (state !== 'complete')
    throw new Error(state)
  return {
    known: toJson(vault.notes.get(2n)!),
  }
}

// New devices

function credentialOf(input: Fields): KeySource {
  if ('password' in input) {
    const secretKey = unhex(input.secret_key)
    return {
      secretKey,
      password: passwordBytes(input.password),
    }
  }
  if ('recovery_code' in input) {
    return {
      recoveryCode: unhex(input.recovery_code),
    }
  }
  return {
    vaultKey: unhex(input.vault_key),
  }
}

function codeOf(json: Fields | undefined): PairingCode | undefined {
  return json && {
    slots: unhex(json.slots_fingerprint),
    files: (json.known ?? []).map(([id, sequence, short]: string[]) => [
      unhex(id!),
      number(sequence),
      unhex(short!),
    ]),
  }
}

export function keySearchCase(input: Fields): Fields {
  const code = codeOf(input.code)
  return {
    vault_key: hex(findKey(VAULT_ID, input.files.map(fileOf), credentialOf(input), code?.slots).vaultKey),
  }
}

export function restoreCase(input: Fields): Fields {
  const device = {
    deviceId: unhex(input.device_id),
    name: input.device_name,
    clockOf: clockOf(input),
  }
  const code = codeOf(input.code)
  const credential = credentialOf(input)
  if ('backup' in input && input.backup.min_reader > 1) {
    openFile(fileOf(input.backup).file, credential)
    return { read_only: true }
  }
  const { vault, reports, notRemoved } = 'backup' in input
    ? restoreBackup(fileOf(input.backup).file, credential, device)
    : joinVault(VAULT_ID, input.files.map(fileOf), input.listed
        ? ids(input.listed)
        : null, credential, device, code)
  const results: Fields = {
    reports: inOrder(reports),
    shared: toJson(vault.shared),
    notes: toJson(vault.notes),
    slots: slotsOf(vault),
    ...savedAfter(input, vault, true),
  }
  if (notRemoved.length > 0)
    results.not_removed = notRemoved.map(hex)
  return results
}

// Uploads

export function uploadCase(input: Fields): Fields {
  const vault = open(input)
  const now = number(input.time_ms)
  const stored = input.stored
    ? fileOf(input.stored).file
    : null
  const marked = (after: Vault, mark: string): Fields => ({
    ...changes(vault, after),
    ...savedAfter(input, after, false, mark),
    mark,
  })
  switch (input.do) {
    case undefined: {
      if (vault.isRemoved)
        return { upload: 'removed' }
      if (!uploads.needsUpload(vault))
        return { upload: 'no' }
      if (!uploads.canUpload(vault))
        return { upload: 'too large' }
      const end = uploads.waitsUntil(vault, now)
      return {
        upload: end === undefined
          ? 'now'
          : {
              after: end.toString(),
            },
      }
    }
    case 'check': {
      const step = uploads.checkOwnUpload(vault, stored)
      return { next: step }
    }
    case 'export': {
      const after = copyOf(vault)
      addUpload(after.notes, after.saved!)
      return marked(after, input.vault.mark === 'finished'
        ? 'finished'
        : 'started')
    }
    case 'start':
    case 'finish': {
      if (vault.isRemoved)
        return { upload: 'removed' }
      const started = uploads.markStarted(vault)
      if (input.do === 'start')
        return marked(started, 'started')
      const after = uploads.markFinished(started, vault.saved!, now)
      if (after === started)
        return marked(started, 'started')
      return {
        ...marked(after, 'finished'),
        last_finished: finishedJson(after.finished!),
      }
    }
    case 'pairing': {
      const { slots, files } = uploads.pairingParts(vault, stored)
      return {
        slots_fingerprint: hex(slots),
        known: files.map(([id, sequence, short]) => [
          hex(id),
          sequence.toString(),
          hex(short),
        ]),
      }
    }
    default: {
      const kind = input.do === 'moved'
        ? 1n
        : 2n
      const file = readVaultFile(uploads.sealNotice(vault, kind, ZERO_SALT, ZERO_NONCE), VAULT_KEY)
      const next = readVaultFile(sealVault({ ...vault, next: vault.next + 1n }, ZERO_SALT, ZERO_NONCE), VAULT_KEY)
      return {
        notice: toJson(file.notes),
        next: toJson(next.notes),
      }
    }
  }
}

// Comparing and copying

function copyFrom(vault: Vault, json: Fields): Copy {
  const { deviceId, file } = fileOf(json)
  const vaultId = json.vault_id === undefined
    ? vault.vaultId
    : unhex(json.vault_id)
  const { header } = openFile(file, { vaultKey: VAULT_KEY }, { vaultId, deviceId })
  const contents = readVaultFile(json.min_reader > 1
    ? fileOf({ ...json, min_reader: 1 }).file
    : file, VAULT_KEY)
  return {
    vaultId,
    vaultKey: VAULT_KEY,
    shared: contents.shared,
    needsNewer: header.minReader > 1,
  }
}

function compareCase(input: Fields, lock: LockInput): Fields {
  const vault = open(input)
  if (!('copy' in input)) {
    const answers = lacks(vault.shared, readMark(encode(fromJson(input.mark))))
    return {
      important: answers.filter(([, answer]) => answer === 'important').map(([id]) => hex(id)),
      others: answers.filter(([, answer]) => answer === 'other').length,
    }
  }
  const copy = copyFrom(vault, input.copy)
  const keys = { ...lock, copyLockKey: input.copy_lock_key && unhex(input.copy_lock_key) }
  if ('picks' in input) {
    const after = bringBack(vault, copy, input.picks.map(({ id, fields }: Fields) => ({
      id: unhex(id),
      fields: fields === undefined
        ? null
        : fields.map(({ field, address, version }: Fields): FieldPick => address === undefined
            ? {
                field: BigInt(field),
                version: version && stamp(version),
              }
            : { address }),
    })), keys)
    return {
      ...changes(vault, after),
      ...savedAfter(input, after, needsSaving(vault, after)),
    }
  }
  const results: Fields = {
    differences: compareWith(vault, copy, keys).map(({ id, here, canBeTaken, differences }) => {
      const result: Fields = {
        id: hex(id),
        here,
        can_take: canBeTaken,
      }
      if (here === 'live' || here === 'trash') {
        result.fields = differences.map((difference) => {
          if ('address' in difference)
            return { address: difference.address }
          const field: Fields = {
            field: Number(difference.field),
          }
          if ('version' in difference)
            field.version = toJson(difference.version)
          if ('earlier' in difference && difference.earlier)
            field.earlier = toJson(difference.earlier)
          return field
        })
      }
      return result
    }),
  }
  const unknown = [
    ...hasUnknownOutsideEntries(vault.shared)
      ? ['vault']
      : [],
    ...copy.needsNewer || hasUnknownOutsideEntries(copy.shared)
      ? ['copy']
      : [],
  ]
  if (unknown.length > 0)
    results.unknown_in = unknown
  if (input.copy.vault_id === undefined)
    results.mark = toJson(markOf(copy.shared))
  return results
}

function copyCase(input: Fields, lock: LockInput): Fields {
  const target = open(input)
  const source = copyFrom(target, input.source)
  const { vault, copied, left, conflicts } = copyEntries(target, source, {
    ...lock,
    sourceLockKey: input.source_lock_key && unhex(input.source_lock_key),
    ids: input.ids
      ? ids(input.ids)
      : null,
    withTrash: input.with_trash === true,
    newIds: input.new_ids
      ? ids(input.new_ids)
      : null,
  })
  return {
    ...changes(target, vault),
    copied: copied.map(pair => pair.map(hex)),
    left: left.map(hex),
    conflicts: conflicts.map(hex),
  }
}

export function sitePasskeyCase(input: Fields, expected: Fields): Fields {
  return ceremony(input, open(input).clock.now, expected.sign_in.signature)
}

/** The areas that the crossing test uses too. */
export const vaultAreas: Record<string, (input: Fields) => Fields> = {
  'clock': clockCase,
  'edit': withLock(editCase),
  'lock': withLock(editCase),
  'key-search': keySearchCase,
  'remember': rememberCase,
  'round': roundCase,
  'restore': restoreCase,
  'upload': uploadCase,
  'compare': withLock(compareCase),
  'copy': withLock(copyCase),
}
