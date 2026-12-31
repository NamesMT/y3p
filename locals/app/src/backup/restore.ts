import type { StoreProblemView } from '@local/ui'
import type { Approval, Bytes, Core, NewDevice, Vault } from '@y3p/core'
import type { Mark, Problem } from '../store/compare'
import type { Draft } from '../store/database'
import type { Changes, Store } from '../store/save'
import type { Row } from '../store/second'
import type { Source } from '../vault/entries'
import type { Typed } from '../vault/protocol'
import { keyOf } from '../keys/access'
import { unsealedIn } from '../keys/lock'
import { compareSaves, isAhead } from '../store/compare'
import { copyId } from '../store/second'
import { forNewDevice } from '../sync/place'
import { contentsOf, entriesOf, numberOf } from '../vault/entries'
import { codeOf, VaultError } from '../vault/protocol'
import { CLOCK } from '../vault/unlock'
import { rewriteCopies } from './copies'

export interface RestoreTarget {
  number: number
  /** The save of its second copy. `null` if only earlier copies are left. */
  copy: string | null
}

/**
 * File ids only tell us which vault to try. The core checks the file itself before use. `missing`: the vault that
 * the file is for.
 */
export async function locate(store: Store, id: string, forgotten: number[], missing?: { number: number, core: Core }): Promise<{ number: number, removed: boolean } | RestoreTarget | null> {
  let target
  let removed
  for (const number of await store.numbers()) {
    if (forgotten.includes(number))
      continue
    const { row, copy } = await store.read(number)
    const match = row ?? copy
    if (match?.vaultId.toHex() === id) {
      if (number === missing?.number && !row && match.removedAt === null) {
        target = { number, copy: match.save.id }
        continue
      }
      if (match.removedAt === null)
        return { number, removed: false }
      removed = { number, removed: true }
    }
  }
  if (!target && missing && !forgotten.includes(missing.number)) {
    const { number, core } = missing
    const { row, copy } = await store.read(number)
    if (!row && !copy && (await readableCopies(core, store, number)).copies[0]?.vault === id)
      target = { number, copy: null }
  }
  return removed ?? target ?? null
}

/**
 * The earlier copies that the core can read, the newest first. Chrome can also give damaged bytes without an error, and
 * these must not hide the older ones. `isDamaged`: there are others.
 */
export async function readableCopies(core: Core, store: Store, number: number): Promise<{ copies: { savedAt: number, file: Bytes, vault: string }[], isDamaged: boolean }> {
  const all = await store.copies(number)
  const copies = all.flatMap(({ savedAt, file }) => {
    try {
      return file
        ? {
            savedAt,
            file,
            vault: core.readIds(file).vault.toHex(),
          }
        : []
    }
    catch (error) {
      if (['CoreStopped', 'OutOfMemory'].includes(codeOf(error)))
        throw error
      return []
    }
  }).reverse()
  return { copies, isDamaged: copies.length < all.length }
}

export function credentialOf(typed: Typed, row?: Row): Approval['credential'] {
  if ('kit' in typed)
    return { type: 'kit', code: typed.kit, password: typed.password }
  if (!row)
    throw new VaultError('KitRequired')
  return { type: 'password', password: typed.password, secretKey: row.secretKey }
}

/** `null` if it is so full that a new device has no room in it. */
function restoreWithRoom(core: Core, file: Uint8Array, typed: Typed) {
  let vault
  try {
    const restored = core.restoreBackup({
      file,
      credential: credentialOf(typed),
      // As long as any name can be, so that saving it later can't fail
      deviceName: 'x'.repeat(1024),
      clock: CLOCK,
    })
    vault = restored.vault
    if (restored.type === 'new')
      vault.seal(null)
    return restored
  }
  catch (error) {
    vault?.lock()
    if (codeOf(error) === 'TooLarge')
      return null
    throw error
  }
}

/** `why`: only a newer version understands it, or it is too full to restore. */
function toRead(file: Uint8Array, source: Source, why: 'newer' | 'full') {
  return {
    /** For the key of its entries with the extra lock */
    file,
    source,
    preview: {
      type: 'readOnly' as const,
      why,
      vault: source.name(),
      savedAt: 'dateMs' in source
        ? numberOf(source.dateMs())
        : null,
      contents: contentsOf(source),
      entries: entriesOf(source, source.list(), why === 'newer'),
    },
  }
}

/** The names of the devices whose removal no longer counts, empty if there is none: `spec/merging.md`, section 10, step 3. */
function namesOf({ vault, notRemoved }: Pick<NewDevice, 'vault' | 'notRemoved'>): string[] {
  const names = new Map(vault.devices().map(({ id, name }) => [
    id.toHex(),
    name,
  ]))
  return notRemoved.map(id => names.get(id.toHex()) ?? '')
}

/** Only in the worker for this restore, until the user chooses a device name and confirms. */
export function prepareRestore(core: Core, file: Uint8Array, typed: Typed) {
  const restored = restoreWithRoom(core, file, typed)
  if (!restored) {
    return toRead(file, core.openBackup({
      file,
      credential: credentialOf(typed),
    }), 'full')
  }
  const { vault } = restored
  if (restored.type === 'readOnly')
    return toRead(file, vault, 'newer')
  const supplied = 'kit' in typed && core.readKit(typed.kit)
  const kit = vault.kit()
  const copy = vault.openCopy(file)
  const date = copy.dateMs()
  copy.wipe()
  return {
    vault,
    /** Approves the new password that has to follow. */
    kit: supplied === 'normal'
      ? (typed as { kit: Uint8Array }).kit.slice()
      : null,
    // A strict kit still works with the password after switching to a normal kit.
    kitSaved: kit && kit.kind === supplied
      ? kit.id
      : null,
    notRemoved: namesOf(restored),
    preview: {
      type: 'restore' as const,
      vault: vault.name(),
      savedAt: numberOf(date),
      counts: contentsOf(vault).counts,
      needsPassword: supplied === 'normal',
    },
  }
}

/** What else there is of a vault. */
interface Rest {
  /** When the newest earlier copy was saved that can be read, if there is neither a row nor a second copy. */
  earlier: number | null
  isDamaged: boolean
}

export function problemOf(problem: Problem, row: Row | null, copy: Row | null, mark: Mark | null, { earlier, isDamaged }: Rest): StoreProblemView {
  if (problem === 'missing' && !row) {
    const exported = mark?.exported ?? copy?.exported
    return {
      state: 'missing',
      copy: copy && { savedAt: copy.savedAt, isLast: compareSaves(copy, null, mark) !== 'olderThanMark' },
      exported: exported
        ? { at: exported.at, kitId: exported.kitId }
        : null,
      earlier,
      isDamaged,
    }
  }
  if (!row || problem === 'missing' || compareSaves(row, copy, mark) !== problem)
    throw new VaultError('Changed')
  // A lagging second copy does not tell us that the database has an earlier key.
  if (copy && !isAhead(copy.save, row.save))
    copy = null
  const password = copy && (row.passwordSet !== copy.passwordSet || row.passwordId !== copy.passwordId)
  const kit = copy && row.kitId !== copy.kitId
  const oldKey = password && kit
    ? 'both'
    : password
      ? 'password'
      : kit ? 'kit' : null
  return {
    state: problem,
    database: row.savedAt,
    copy: copy?.savedAt ?? null,
    oldKey,
  }
}

/** A damaged draft stays in the list as unreadable. */
export function reseal(vault: Vault, draft: Draft): Draft {
  let plain
  try {
    plain = vault.openLocal(draft.device, 'draft', draft.sealed)
  }
  catch (error) {
    if (codeOf(error) === 'Damaged')
      return draft
    throw error
  }
  try {
    const device = vault.device()
    return {
      ...draft,
      device,
      sealed: vault.sealLocal(device, 'draft', plain),
    }
  }
  finally {
    plain.fill(0)
  }
}

export interface Settled {
  other: string | null
  deleted: number
  oldCopyLeft: boolean
  /** The names of devices that had been removed, and can come back with the next sync. */
  notRemoved: string[]
}

/** Opens the second copy as a new device. No saved state of the old device goes along. */
export async function recover(core: Core, store: Store, taken: Row, other: Row | null, typed: Typed) {
  const { key } = await keyOf(core, taken, typed, () => store.copies(taken.number))
  const restored = core.restoreBackup({
    file: taken.file,
    credential: { type: 'sessionKey', key },
    deviceName: '',
    clock: CLOCK,
  })
  if (restored.type !== 'new')
    throw new VaultError('NeedsNewerVersion')
  const { vault } = restored
  if (vault.id().toHex() !== taken.vaultId.toHex())
    throw new VaultError('WrongPlace')
  const name = vault.devices().find(device => device.id.toHex() === taken.deviceId.toHex())?.name
  if (name)
    vault.renameDevice(name)
  const { changes, deleted } = await rewriteCopies(vault, store, taken.number, other?.file ?? null)
  // The old password may be the one that was typed.
  const { password, kit } = taken.oldAccess ?? {}
  const isNeeded = (id: string) => id === password || id === kit
  const unsealed = await unsealedIn(vault, [
    ...changes.copies.filter(({ id, file }) => file || isNeeded(id)).map(({ file }) => file),
    ...changes.replaced
      ? [changes.replaced]
      : [],
  ], () => store.drafts(taken.number))
  changes.copies = changes.copies.filter(({ id }) => !isNeeded(id))
  const save: Changes = {
    ...changes,
    row: {
      ...taken,
      ...vault.seal(null),
      deviceId: vault.device(),
      secretKey: restored.secretKey,
      exported: taken.exported && { ...taken.exported, mark: null },
      sync: taken.sync && forNewDevice(vault, taken.sync, taken.deviceId),
      // The user may have turned it off since.
      passkey: undefined,
      // A form that is open in another page can still have what was there before.
      erasure: crypto.randomUUID(),
      unsealed,
    },
    drafts: {
      change: draft => reseal(vault, draft),
    },
  }
  return {
    save,
    key: vault.sessionKey(),
    needsPassword: 'kit' in typed && core.readKit(typed.kit) === 'normal',
    deleted,
    other: other && changes.replaced
      ? copyId(other)
      : null,
    notRemoved: namesOf(restored),
  }
}
