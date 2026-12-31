import type { Answer, Answers, Bytes, EntryRemoval, RemovedEntry, Report, StartedUpload, StoredFile, UploadNeed, Vault } from '@y3p/core'
import type { Row, SyncState } from '../store/second'
import type { Saving } from '../vault/operations'
import type { Place } from './place'
import type { Tag } from './storage'
import { reseal } from '../backup/restore'
import { unsealedAfter } from '../keys/lock'
import { copyId } from '../store/second'
import { VaultError } from '../vault/protocol'
import { clockWith } from '../vault/unlock'
import { forNewDevice, placeOf, syncOf } from './place'

// What a round and an upload change: `spec/merging.md`, sections 7 to 9. Each runs under the lock of the vault, on
// what is saved now, while `run.ts` holds the lock of the uploads. None of them talks to a storage.

const HOUR = 3_600_000
const DAY = 24 * HOUR

/** A file that was read, with what is needed to know it again. */
export interface ReadFile extends StoredFile {
  bytes: Bytes
  tag: Tag
}

/** What has to be the same as when the storage was asked. */
export function syncNow({ found }: Saving, id: string): SyncState {
  if (found.sync?.id !== id || found.removedAt !== null)
    throw new VaultError('Changed')
  return found.sync
}

export interface Start {
  sync: SyncState
  place: Place
  /** The one that the vault has left */
  old: Place | null
  vault: string
  device: string
  need: UploadNeed['type']
  /** Another device has removed this one. */
  isRemoved: boolean
}

/** Where and as whom to sync. `null` if this vault is not synced. */
export function startSync({ vault, found }: Saving): Start | null {
  if (!found.sync || found.removedAt !== null)
    return null
  return {
    sync: found.sync,
    place: placeOf(vault, found.sync),
    old: found.sync.old
      ? placeOf(vault, found.sync.old)
      : null,
    vault: found.vaultId.toHex(),
    device: found.deviceId.toHex(),
    need: vault.isReadOnly()
      ? 'no'
      : vault.needsUpload().type,
    isRemoved: found.state.removed,
  }
}

type Merged = {
  /** The files that this version cannot read, or that a removed device changed. */
  left: string[]
  reports: Report[]
  /** For the next round, while a question is open. */
  answers: Answers | null
} & (
  | { type: 'complete' | 'newDevice' | 'removed' | 'refused' }
  | { type: 'ask', entries: RemovedEntry[], tooLarge: boolean }
)

const NOT_MERGED: Report['type'][] = [
  'unreadable',
  'notRecognised',
  'needsNewerVersion',
  'removedDeviceChanged',
]

/**
 * `listed`: all devices with a file in the storage. `null`: these files are from the place that the vault has left,
 * which says nothing about what is missing. `ownFile`: the fingerprint of the own one, if it is in `files`. `ahead`:
 * how far the clock of the storage is ahead of this one. `given`: with these answers too.
 */
export function mergeFiles(saving: Saving, id: string, files: ReadFile[], listed: string[] | null, before: Answers | null, given: GivenAnswer[], ownFile: string | null = null, ahead: number | null = null): Merged {
  const { vault, found, changes } = saving
  const sync = checkClock(saving, id, ahead)
  const answers = given.length
    ? answer(before ?? saving.core.newAnswers(), given)
    : before
  const entries = vault.list()
  const round = vault.prepareRound(files, listed && listed.map(device => Uint8Array.fromHex(device)), answers)
  const outcome = round.outcome()
  const toSave = outcome.type === 'complete'
    ? vault.finishRound(round, found)
    : vault.stopRound(round, found)
  const reports = round.reports()
  const left = reports.flatMap(report => NOT_MERGED.includes(report.type) && 'device' in report
    ? report.device.toHex()
    : [])
  // This one left its notice itself before it came back: if that was another copy of it, this one has a new id by now. And whoever
  // was removed can't say where the vault is.
  const leftOut = [
    vault.device().toHex(),
    ...vault.devices().filter(({ removed }) => removed).map(({ id }) => id.toHex()),
  ]
  const all = {
    reports: reports.filter(report => isNews(report, sync, listed, leftOut)),
    left,
    answers: round.takeAnswers(),
  }
  // Read each time, so that this one waits for as long as they are there.
  const notices = listed
    ? all.reports.flatMap(report => report.type === 'moved'
        ? report.device.toHex()
        : [])
    : []
  const row: Partial<Row> = {}
  if (sync !== found.sync)
    row.sync = sync
  if (toSave.type === 'state')
    row.state = toSave.state
  if (outcome.type === 'complete') {
    Object.assign(row, afterRound(found, sync, files, listed, new Set([
      ...left,
      ...notices,
    ]), reports, vault))
    const unsealed = unsealedAfter(saving, entries)
    if (unsealed?.join() !== found.unsealed?.join())
      row.unsealed = unsealed
  }
  const there = listed
    ? copyIn(vault, sync, files, listed, reports, ownFile)
    : sync.copy
  // A round that waits for an answer has seen all the same that the file is gone.
  const copy = outcome.type === 'complete' || !there
    ? there
    : sync.copy
  if (copy !== sync.copy && toSave.type !== 'asNewDevice') {
    row.sync = {
      ...(row.sync ?? sync),
      copy,
      // It has worked, whoever tried it.
      attempt: copy
        ? undefined
        : sync.attempt,
    }
  }
  if (toSave.type === 'asNewDevice') {
    row.deviceId = toSave.new
    row.sync = forNewDevice(vault, row.sync ?? sync, toSave.old)
    // A new secret of the other copy of this device could be missing from the backup.
    row.exported = found.exported && { ...found.exported, mark: null }
    changes.drafts = {
      change: draft => reseal(vault, draft),
    }
  }
  // Its sealed key may not stay in the older second copy either.
  if ('passkey' in row && found.passkey)
    changes.bothCopies = true
  if (Object.keys(row).length)
    changes.row = row
  switch (outcome.type) {
    case 'complete':
      return {
        ...all,
        type: toSave.type === 'asNewDevice'
          ? 'newDevice'
          : 'complete',
      }
    case 'removed':
      return { ...all, type: 'removed' }
    case 'refused':
      if (outcome.error !== 'TooLarge')
        throw new VaultError(outcome.error)
      return { ...all, type: 'refused' }
    default:
      return {
        ...all,
        type: 'ask',
        entries: outcome.entries,
        tooLarge: outcome.type === 'tooLargeToKeep',
      }
  }
}

/**
 * Before anything is merged with a wrong clock. A difference of more than a day is kept for the next time that the
 * vault is opened. A smaller one is not: this clock can go wrong later.
 */
function checkClock(saving: Saving, id: string, ahead: number | null): SyncState {
  const sync = syncNow(saving, id)
  if (ahead === null)
    return sync
  saving.vault.checkClock(clockWith(ahead))
  if (Math.abs(ahead) <= DAY) {
    return sync.ahead === undefined
      ? sync
      : { ...sync, ahead: undefined }
  }
  return sync.ahead !== undefined && Math.abs(ahead - sync.ahead) < HOUR
    ? sync
    : { ...sync, ahead }
}

/** Not what only looks wrong because the vault has moved. */
function isNews(report: Report, sync: SyncState, listed: string[] | null, leftOut: string[]): boolean {
  if (!listed)
    return report.type !== 'moved'
  if (report.type === 'moved' && leftOut.includes(report.device.toHex()))
    return false
  // Nothing of this device was ever there.
  if (report.type === 'storageWentBack')
    return !!sync.sent
  return report.type !== 'missing' || !sync.waiting?.includes(report.device.toHex())
}

/** Only what is new, so that a round without news saves nothing. */
function afterRound(found: Row, sync: SyncState, files: ReadFile[], listed: string[] | null, left: Set<string>, reports: Report[], vault: Vault): Partial<Row> {
  const now = Date.now()
  const row: Partial<Row> = {}
  const read = new Map(files.map(({ device, tag }) => [
    device.toHex(),
    { tag, at: now },
  ]))
  // One that is not in the storage any more is not known either: it could come back with other contents.
  const before = listed
    ? sync.known
    : sync.old!.known
  const known = Object.fromEntries((listed ?? Object.keys({
    ...before,
    ...Object.fromEntries(read),
  })).flatMap((device) => {
    const file = left.has(device)
      ? undefined
      : read.get(device) ?? before[device]
    return file
      ? [
          [device, file],
        ]
      : []
  }))
  const waiting = listed
    ? sync.waiting?.filter(device => !listed.includes(device))
    : [
        ...sync.waiting ?? [],
        // Who joined there after the vault had moved.
        ...vault.devices().filter(({ removed }) => !removed).map(({ id }) => id.toHex()).filter(id => read.has(id) && !left.has(id)
          && id !== found.deviceId.toHex() && !sync.known[id] && !sync.waiting?.includes(id)),
      ]
  if (read.size || Object.keys(before).length !== Object.keys(known).length || (waiting?.length ?? 0) !== (sync.waiting?.length ?? 0)) {
    row.sync = listed
      ? {
          ...sync,
          known,
          waiting: waiting?.length ? waiting : undefined,
        }
      : {
          ...sync,
          waiting: waiting?.length ? waiting : undefined,
          old: { ...sync.old!, known },
        }
  }
  const password = reports.some(({ type }) => type === 'passwordChanged')
  const kit = reports.some(({ type }) => type === 'kitChanged')
  if (password || kit) {
    // Not a later one instead: the user may know only the first.
    row.oldAccess = {
      ...password && {
        password: copyId(found),
      },
      ...kit && {
        kit: copyId(found),
      },
      ...found.oldAccess,
    }
  }
  if (password) {
    row.passwordSet = found.passwordSet + 1
    row.passwordId = crypto.randomUUID()
    row.passkey = undefined
  }
  return row
}

/** What the storage has of this device, if it is what this device uploaded. */
function copyIn(vault: Vault, { sent, copy }: SyncState, files: ReadFile[], listed: string[], reports: Report[], ownFile: string | null): SyncState['copy'] {
  const own = vault.device().toHex()
  if (!listed.includes(own) || reports.some(report => report.type === 'storageWentBack' || ('device' in report && report.device.toHex() === own)))
    return undefined
  // Not read again: it has the tag that it had.
  if (ownFile === null || ownFile === copy?.file)
    return copy
  if (ownFile !== sent?.file)
    return undefined
  const { bytes } = files.find(({ device }) => device.toHex() === own)!
  return {
    ...sent,
    at: Date.now(),
    mark: vault.sealLocal(vault.device(), 'draft', vault.markOf(bytes)),
  }
}

/** What the user decided about an entry that a round would remove. */
export interface GivenAnswer { id: string, removal: EntryRemoval, answer: Answer }

function answer(answers: Answers, given: GivenAnswer[]): Answers {
  given.forEach(({ id, removal, answer }) => answers.add([
    {
      id: Uint8Array.fromHex(id),
      removal,
    },
  ], answer))
  return answers
}

type UploadStarted
  = | { type: 'upload', file: Bytes, fingerprint: string, upload: StartedUpload }
  /** `again`: something had to be saved first. */
    | { type: 'no' | 'later' | 'tooLarge' | 'removed' | 'roundFirst' | 'newerVersion' | 'again' }

/** `stored`: the own file, just read from the storage. `isAsked`: the user wants it now. */
export function startUpload(saving: Saving, id: string, stored: Bytes | null, isAsked: boolean): UploadStarted {
  const { vault, found, changes } = saving
  syncNow(saving, id)
  const need = vault.needsUpload()
  if (need.type === 'saveFirst')
    return { type: 'again' }
  if (need.type === 'after' && !isAsked)
    return { type: 'later' }
  if (need.type !== 'now' && need.type !== 'after')
    return { type: need.type }
  const check = vault.checkBeforeUpload(stored)
  if (check.type === 'roundFirst')
    return { type: check.type }
  if (check.type !== 'continue')
    return { type: 'newerVersion' }
  const start = vault.uploadStarted(found, check.ready)
  if (start.type !== 'upload') {
    return {
      type: start.type === 'removed'
        ? start.type
        : 'again',
    }
  }
  const fingerprint = start.state.file.toHex()
  changes.row = {
    state: start.state,
    sync: {
      ...found.sync!,
      sent: {
        file: fingerprint,
        kitId: vault.kit()?.id ?? null,
        passwordSet: found.passwordSet,
      },
    },
  }
  return {
    type: 'upload',
    file: found.file,
    fingerprint,
    upload: start.upload,
  }
}

/** The storage has the file. */
export function finishUpload(saving: Saving, id: string, upload: StartedUpload): void {
  const { vault, found, changes } = saving
  syncNow(saving, id)
  const state = vault.uploadFinished(found, upload)
  if (state)
    changes.row = { state }
}

/** Also for a new login. What is known of the files stays only if they are the same ones: `isSame`. */
export function setPlace({ vault, found, changes }: Saving, place: Place | null, isSame = false, attempt?: string): void {
  const { known, ...login } = place
    ? syncOf(vault, place)
    : {} as SyncState
  changes.row = {
    sync: place
      ? {
          known,
          ...(isSame && found.sync),
          ...login,
          attempt,
        }
      : undefined,
  }
}

/** Whether the storage gave back the last upload as it was sent. */
export function isReadBack({ sync }: Pick<Row, 'sync'>): boolean {
  return !!sync?.copy && sync.copy.file === sync.sent?.file
}
