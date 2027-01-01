import type { EntryView, Shown } from '@local/ui'
import type { Core, HistoryField, OneTimeCode, Saved, Vault } from '@y3p/core'
import type { Unsealed } from '../keys/lock'
import type { Changes, Store } from '../store/save'
import type { Row } from '../store/second'
import type { Source } from './entries'
import type { drafts, FormAnswer } from './forms'
import type { SeenOpen, Show, Typed } from './protocol'
import { copies } from '../backup/copies'
import { finishExport, startExport } from '../backup/export'
import { partsOf, plainFile } from '../backup/plain'
import { backupStatus, changesSinceExport, copyAt, copyThere } from '../backup/status'
import { addEntries, lookFor } from '../import/add'
import { answerFor, approved, confirmAccess, passwordShown } from '../keys/access'
import { clearVersions, eraseEntries } from '../keys/erase'
import { endFresh, noteOldStorage, tickFresh } from '../keys/fresh'
import { confirmKit, newKit } from '../keys/kit'
import { deleteCopies, lockEntry, sealAfter, unlockEntry } from '../keys/lock'
import { addPasskey, passkeyOf, removePasskey } from '../keys/passkey'
import { createSitePasskey, signIn } from '../site-passkeys/operations'
import { isCloud } from '../sync/names'
import { accountIn, placeOf } from '../sync/place'
import { entriesOf } from './entries'
import { saveForm } from './forms'
import { editEntry, keyOf, revealSome, valueOf } from './locks'
import { codeOf, VaultError } from './protocol'
import { codeViews, markRecoveryCode } from './recovery-codes'
import { chooseVersion, versionsOf, versionText } from './versions'

// What pages can do with an open vault. Each function runs in the vault worker, and gets and gives plain data. What needs
// the key of an entry with the extra lock takes it from `locks.ts`, and throws `Locked` if it is not there.

/** What an operation that changes the vault works on. It runs under the lock of the vault. */
export interface Saving {
  core: Core
  /** Opened from `found`. */
  vault: Vault
  /** What is saved now. */
  found: Row
  store: Store
  /** For what goes into the same transaction beside the changed file. */
  changes: Omit<Changes, 'row'> & { row?: Partial<Changes['row']>, /** In place of what is sealed by itself. */ sealed?: Saved }
}

const idOf = (id: string): Uint8Array => Uint8Array.fromHex(id)

function codeNow(read: () => OneTimeCode): Shown {
  // Before: then a second that ends in between makes it end too early, never too late.
  const now = Math.floor(Date.now() / 1000)
  const { code, validSeconds } = read()
  return { code, until: (now + validSeconds) * 1000 }
}

/** These change nothing. */
export const shows = {
  lookFor,

  code(vault: Vault, id: string): Shown {
    const key = keyOf(vault, id)
    return codeNow(() => key
      ? vault.codeLocked(key)
      : vault.code(idOf(id)))
  },

  /**
   * For a list that shows them all: one answer, or a large vault keeps the page busy. Without those that fail,
   * and never one with the extra lock, also while its key is there for something else.
   */
  codes(vault: Vault, ids: string[]): Record<string, Shown> {
    const codes: Record<string, Shown> = {}
    for (const id of ids) {
      try {
        codes[id] = codeNow(() => vault.code(idOf(id)))
      }
      catch (error) {
        if (codeOf(error) === 'CoreStopped')
          throw error
      }
    }
    return codes
  },

  /** The value of a secret field that is in use. */
  secret(vault: Source, id: string, field: HistoryField): Shown {
    const version = revealSome(vault, id, field).find(({ current }) => current)
    if (!version)
      throw new VaultError('NotFound')
    return {
      text: valueOf(version),
      ...version.recoveryCodes && {
        codes: codeViews(version.recoveryCodes),
      },
    }
  },

  /** Whether this is the password in use. `null` if that needs a key that is not there, or does not open. */
  hasPassword(vault: Source, id: string, password: string): boolean | null {
    const version = revealSome(vault, id, 'password').find(({ current }) => current)
    return version?.locked || version?.unreadable
      ? null
      : version?.value === password
  },

  /**
   * What the vault has now that it lacked at `sealed`, a mark of this device, without the trash. `others` have smaller
   * changes.
   */
  changedSince(vault: Vault, sealed: Uint8Array): { entries: EntryView[], others: number, hasUnknown: boolean } {
    const mark = vault.openLocal(vault.device(), 'draft', sealed)
    const { important, others } = vault.changedSince(mark)
    mark.fill(0)
    const ids = new Set(important.map(id => id.toHex()))
    return {
      entries: entriesOf(vault, vault.list().filter(({ id }) => ids.has(id.toHex())), true),
      others,
      hasUnknown: vault.hasUnknownOutsideEntries(),
    }
  },

  versions: versionsOf,
  version: versionText,
  plainParts: partsOf,
  plainFile,
  signIn,
} satisfies Record<Show, unknown>

/**
 * These are saved. They run again if the database was closed, and always on what is saved now, also if
 * another page saved first. So they change nothing but the vault and `changes`.
 */
export const edits = {
  ...copies,
  addEntries,
  startExport,
  finishExport,
  newKit,
  confirmKit,
  confirmAccess,
  passwordShown,
  addPasskey,
  removePasskey,
  tickFresh,
  noteOldStorage,
  endFresh,
  eraseEntries,
  clearVersions,
  lockEntry,
  unlockEntry,
  deleteCopies,
  createSitePasskey,

  /** `null` if it was saved but the answer got lost. */
  saveForm: saveForm as (...args: Parameters<typeof saveForm>) => Promise<FormAnswer | null>,

  trash({ vault }: Saving, ids: string[]): void {
    ids.forEach(id => vault.trash(idOf(id)))
  },

  restore({ vault }: Saving, ids: string[]): void {
    ids.forEach(id => vault.restore(idOf(id)))
  },

  chooseVersion(saving: Saving, id: string, field: HistoryField, version: string, lost: string[]): Promise<Unsealed> | undefined {
    const { vault } = saving
    const before = vault.list()
    chooseVersion(vault, id, field, version, lost)
    return sealAfter(saving, before, [id])
  },

  /** For `used: false`, the code gets another id: nothing takes a mark from one. Only that needs the key. */
  markRecoveryCode,

  /** Also if another page allowed it meanwhile: then its choice about subdomains stays. */
  addWebsite(saving: Saving, id: string, address: string): Promise<Unsealed> | undefined {
    const { vault } = saving
    const before = vault.list()
    const entry = before.find(entry => entry.id.toHex() === id)
    if (entry?.websites.some(website => website.address === address))
      return
    editEntry(vault, id, [
      { type: 'addWebsite', address, subdomains: false },
    ])
    return sealAfter(saving, before, [id])
  },

  renameVault({ vault }: Saving, name: string): void {
    vault.renameVault(name)
  },

  renameDevice({ vault }: Saving, name: string): void {
    vault.renameDevice(name)
  },

  /**
   * No copy on this device opens with the old password afterwards. Gives how many could not be rewritten and
   * are gone, or `null` if the password was changed but the answer got lost.
   */
  async changePassword(saving: Saving, typed: Typed, password: Uint8Array, passwordId: string): Promise<number | null> {
    const { vault, found, changes } = saving
    await approved(saving, typed, approval => vault.changePassword(approval, password, 'standard'))
    changes.row = {
      passwordSet: found.passwordSet + 1,
      passwordId,
      passkey: undefined,
    }
    return await answerFor(saving, ['password'])
  },
}

export type Operations = typeof shows & typeof drafts & typeof edits

/** What shows whether a save was done whose answer never came. */
export type Proof
  /** The draft of the form is gone. */
  = | { draft: string }
  /** Only this change can confirm the save. A later change may have replaced it. */
    | { passwordSet: number | undefined, passwordId: string }

const DAY = 24 * 3_600_000
const DUE = 30 * DAY

/** What the lists of a page show, without secrets. */
export function viewOf(vault: Vault, row: Row): SeenOpen {
  const kit = vault.kit()
  const readOnly = vault.isReadOnly() || vault.isRemoved()
  const list = vault.list()
  const unsealed = new Set(row.unsealed)
  const due = BigInt(Date.now() - DUE)
  const clock = vault.clock()
  const there = copyThere(vault, row)
  const others = vault.devices().filter(({ id, removed }) => !removed && id.toHex() !== row.deviceId.toHex()).map(({ id }) => id.toHex())
  return {
    name: vault.name(),
    readOnly,
    passwordSet: row.passwordSet,
    kit: kit && {
      id: kit.id,
      kind: kit.kind,
      createdAt: Number(kit.createdMs),
    },
    backup: backupStatus(row, kit, changesSinceExport(vault, row), there),
    clock,
    // The core compares only with other devices. The clock is wrong now, or it was then.
    savedLater: clock === 'fine' && row.savedAt - Date.now() > DAY
      ? row.savedAt
      : null,
    // Either way, a save from later never makes this too many.
    trashDue: clock === 'fine'
      ? list.filter(({ inTrash }) => inTrash !== null && inTrash <= due).length
      : 0,
    entries: entriesOf(vault, list, readOnly).map(entry => (entry.locked || entry.sealed.length) && unsealed.has(entry.id)
      ? { ...entry, unsealedHere: true }
      : entry),
    newAccess: row.oldAccess?.password
      ? 'password'
      : row.oldAccess?.kit
        ? 'kit'
        : null,
    hasPasskey: !!passkeyOf(row),
    fresh: row.fresh ?? null,
    sync: row.sync
      ? {
          id: row.sync.id,
          type: row.sync.type,
          address: row.sync.address,
          account: isCloud(row.sync.address)
            ? accountIn(placeOf(vault, row.sync))
            : null,
          old: row.sync.old
            ? { type: row.sync.old.type, address: row.sync.old.address }
            : null,
          others,
          waiting: others.filter(id => row.sync!.waiting?.includes(id)),
          newPassword: !!row.oldAccess?.password,
          newKit: !!row.oldAccess?.kit,
          copyAt: copyAt(row, kit, there),
          device: row.deviceId.toHex(),
          devices: Object.fromEntries(vault.devices().map(({ id, name }) => [
            id.toHex(),
            name,
          ])),
        }
      : null,
  }
}
