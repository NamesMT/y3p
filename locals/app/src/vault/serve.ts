import type { Bytes, Core, HistoryField, Lock, Saved, Vault } from '@y3p/core'
import type { RestoreTarget, Settled } from '../backup/restore'
import type { CopiedEntries, CopyOptions, CopySource } from '../keys/copy'
import type { Passkey } from '../passkey'
import type { Mark, Problem } from '../store/compare'
import type { Place as StorePlace } from '../store/database'
import type { Choice, Keeper, Loss, SaveResult, Store } from '../store/save'
import type { Fresh, Row, Step } from '../store/second'
import type { JoinFrom, JoinPreview } from '../sync/join'
import type { Place } from '../sync/place'
import type { Source } from './entries'
import type { Drafting, Form, FormAnswer, FormState } from './forms'
import type { ExportedPasskeys } from './locks'
import type { Operations, Proof, Saving } from './operations'
import type { Announced, Asked, FromPasskey, Given, Need, NoStore, Said, Seen, SeenOpen, Typed } from './protocol'
import { loadCore } from '@y3p/core'
import { fileBytes, rewriteCopies } from '../backup/copies'
import { doubtExport } from '../backup/export'
import { passkeysOf } from '../backup/plain'
import { credentialOf, locate, prepareRestore, problemOf, readableCopies, recover, reseal } from '../backup/restore'
import { isSame } from '../bytes'
import { approved, keyOf } from '../keys/access'
import { copyVault } from '../keys/copy'
import { sealLeft, unsealedIn } from '../keys/lock'
import { keyFrom, lockFrom, passkeyOf } from '../keys/passkey'
import { compareSaves } from '../store/compare'
import { isSamePlace } from '../store/database'
import { choiceOf, openStore, replaceDatabase } from '../store/save'
import { copyId, readSecondCopy, secondCopyNumbers } from '../store/second'
import { outcomeOf, syncCalls } from '../sync/calls'
import { checkFirst } from '../sync/http'
import { Joining, UnreadFile } from '../sync/join'
import { askForLogins } from '../sync/login'
import { syncOf } from '../sync/place'
import { datesOf, putBack, removedVaults, removeVault, startErasing } from '../vaults/removed'
import { isKnown } from './entries'
import { drafts } from './forms'
import { keyOf as entryKeyOf, giveKeys, Keys, lockOf } from './locks'
import { edits, shows, viewOf } from './operations'
import { closed, codeOf, isDrafting, isNoStore, isShow, VaultError, wipe } from './protocol'
import { CLOCK, unlock } from './unlock'

// The vault worker. It has the core and the store, and holds the open vaults of its page. To lock one, the
// page ends the worker: so everything here can stop at any moment.

const say = (said: Said, transfer: Transferable[] = []): void => postMessage(said, { transfer })

/**
 * Asks the page, which has `platform.local`. A worker that was ended gets no answer. So a save that
 * has not read its mark by then is never made.
 */
function ask<T>(need: Need): Promise<T> {
  const { port1, port2 } = new MessageChannel()
  return new Promise((resolve, reject) => {
    port1.onmessage = ({ data }: MessageEvent<Given>) => {
      if (data)
        resolve(data.value as T)
      else
        reject(new VaultError('Unknown'))
    }
    say({ type: 'need', need }, [port2])
  })
}

askForLogins((account, ended) => ask({ need: 'login', account, ended }))
checkFirst(() => ask({ need: 'maySend' }))

const markOf = (number: number) => () => ask<Mark | null>({ need: 'mark', number })

// The store.

interface OpenStore {
  place: StorePlace
  store: Store
}

const channel = new BroadcastChannel('y3p')

const keeper: Keeper = {
  state: () => ask({ need: 'database' }),
  mark: number => markOf(number)(),
  numbers: async () => ({
    marked: await ask({ need: 'marked' }),
    forgotten: await ask({ need: 'forgotten' }),
  }),
  begin: () => ask({ need: 'beginDatabase' }),
  use: place => ask({ need: 'useDatabase', place }),
  end: () => ask({ need: 'endOldDatabase' }),
}

let step: Step | undefined
let opening: Promise<OpenStore | null> = Promise.resolve(null)
/** The database did not open in the worker before this one. If it does not open here either, nobody tries it again. */
let isSecondTry = false

/** One after the other, so that none is opened twice. */
function openNext<T extends OpenStore | null>(open: (current: OpenStore | null) => Promise<T>): Promise<T> {
  const next = opening.catch(() => null).then(open)
  opening = next
  return next
}

/** Each time where the vaults are now: another page may have made a new database. */
async function theStore(): Promise<Store> {
  const { store } = await openNext(async (current) => {
    const { place, hasOld, hasFailed, stopped } = await keeper.state()
    // What is open here goes on, also if another page could not open it.
    if (current && isSamePlace(current.place, place))
      return current
    if (stopped)
      throw new VaultError('NoDatabase')
    const store = await openStore(place, hasOld ? keeper : undefined, step).catch(async (error) => {
      throw isSecondTry && codeOf(error) === 'CannotOpen' && await ask<boolean>({ need: 'stopDatabase', place })
        ? new VaultError('NoDatabase')
        : error
    })
    if (hasFailed)
      await ask({ need: 'databaseOpened' })
    return { place, store }
  })
  return store
}

/** Once more if the database was closed. */
async function withStore<T>(run: (store: Store) => Promise<T>): Promise<T> {
  const store = await theStore()
  try {
    return await run(store)
  }
  catch (error) {
    if (codeOf(error) !== 'Closed')
      throw error
    void openNext(async current => current?.store === store
      ? null
      : current)
    return await run(await theStore())
  }
}

// What is saved.

interface Found extends Pick<Seen, 'copyFor' | 'lacksLast' | 'hasOldAccess' | 'secondCopyFailed' | 'oldCopyLeft'> {
  row: Row
  /** `false`: another page kept the lock, so nobody has looked at the second copy. */
  isSure: boolean
}

function flagsOf({ secondCopy, oldCopyLeft }: SaveResult) {
  return {
    secondCopyFailed: secondCopy === 'failed',
    oldCopyLeft,
  }
}

/** In milliseconds, for the lock of a vault that is only opened: that works without it too. */
const OPEN_LIMIT = 1000
/** The same for a draft: when a vault locks, its last one has 300 milliseconds for everything. */
const DRAFT_LIMIT = 50

/**
 * What is saved, without the lock, which a frozen page can hold for ever. `null` if it does not look right
 * twice in a row: only the lock makes certain that something is wrong.
 */
async function findWithoutLock(number: number): Promise<Row | null> {
  let found: Row | null = null
  for (let i = 0; i < 2; i++) {
    const mark = await markOf(number)()
    const { row, copy } = await withStore(store => store.read(number))
    if (!row || !['fine', 'copyBehind'].includes(compareSaves(row, copy, mark)))
      return null
    found = row
  }
  return found
}

/**
 * Reads a vault, and writes what its second copy lacks. If another page keeps the lock, the next save writes
 * that. On a full disk, and without a database, it gives the second copy.
 */
async function find(number: number, limit = OPEN_LIMIT): Promise<Found> {
  try {
    let row!: Row
    const result = await withStore(store => store.save(number, markOf(number), async (found) => {
      row = found!
      return null
    }, limit))
    say({ type: 'mark', number, mark: result.mark })
    return {
      row,
      copyFor: null,
      lacksLast: false,
      hasOldAccess: false,
      isSure: true,
      ...flagsOf(result),
    }
  }
  catch (error) {
    const code = codeOf(error)
    const copyFor = isNoStore(code)
      ? code
      : null
    if (!copyFor && code !== 'Busy')
      throw error
    // Before the copy: see `compareSaves`.
    const mark = await markOf(number)()
    const row = copyFor
      ? await readSecondCopy(number)
      : await findWithoutLock(number)
    if (!row)
      throw error
    return {
      row,
      copyFor,
      isSure: !!copyFor,
      lacksLast: !!copyFor && compareSaves(row, null, mark) === 'olderThanMark',
      hasOldAccess: !!copyFor && !!row.oldAccess,
      secondCopyFailed: false,
      oldCopyLeft: false,
    }
  }
}

// The open vaults.

interface Open {
  key: Uint8Array
  /** `null` after a failed save: what is saved is opened again before anything else. */
  loaded: Loaded | null
  /** Of the extra lock. They stay when the vault is opened again. */
  keys: Keys
}

interface Loaded extends Omit<Found, 'row'> {
  vault: Vault
  /** The file and more, as it was saved last. */
  row: Row
}

const vaults = new Map<number, Open>()

const queues = new Map<number, Promise<unknown>>()

/** One after the other for each vault. */
function inOrder<T>(numbers: number[], run: () => Promise<T>): Promise<T> {
  const before = numbers.map(number => queues.get(number))
  const running = Promise.all(before).then(run)
  const ended = running.catch(() => {})
  numbers.forEach(number => queues.set(number, ended))
  return running
}

/** Wipes what is in memory. */
function unload(open: Open): void {
  try {
    open.loaded?.vault.lock()
  }
  catch {
    // The core stopped, and wiped everything itself.
  }
  open.loaded = null
}

function openOf(number: number): Open {
  const open = vaults.get(number)
  if (!open)
    throw new VaultError('NotOpen')
  return open
}

function openSaved({ key, keys }: Open, core: Core, row: Row): Vault {
  const vault = unlock(core, row, { type: 'sessionKey', key })
  giveKeys(vault, keys)
  return vault
}

/** Opens what is saved now, and says what is in it. */
async function load(number: number, limit?: number): Promise<Loaded> {
  const open = openOf(number)
  const [found, core] = await Promise.all([
    find(number, limit),
    loadCore(),
  ])
  const before = open.loaded
  unload(open)
  open.loaded = {
    ...found,
    // What was wrong with the second copy is so until somebody has looked again.
    ...(!found.isSure && before && {
      secondCopyFailed: before.secondCopyFailed,
      oldCopyLeft: before.oldCopyLeft,
    }),
    vault: openSaved(open, core, found.row),
  }
  seeLoaded(number, open.loaded)
  return open.loaded
}

async function loaded(number: number): Promise<Loaded> {
  return openOf(number).loaded ?? await load(number)
}

/** Again if another page erased something meanwhile, which this one may not have heard. Up to 3 times in all. */
async function withLatest<T>(number: number, run: (loaded: Loaded) => Promise<T>): Promise<T> {
  let latest = await loaded(number)
  for (let tries = 1; ; tries++) {
    try {
      return await run(latest)
    }
    catch (error) {
      if (codeOf(error) !== 'Changed' || tries === 3)
        throw error
      latest = await load(number, DRAFT_LIMIT)
    }
  }
}

function see(number: number, found: Found, open: SeenOpen | null): void {
  const { row, copyFor, lacksLast, hasOldAccess, secondCopyFailed, oldCopyLeft } = found
  say({
    type: 'seen',
    seen: {
      number,
      removed: row.removedAt !== null,
      problem: null,
      copyFor,
      lacksLast,
      hasOldAccess,
      secondCopyFailed,
      oldCopyLeft,
      open,
    },
  })
}

function seeLoaded(number: number, loaded: Loaded): void {
  see(number, loaded, viewOf(loaded.vault, loaded.row))
}

/** The vault cannot be opened, or not stay open: the user has to do something first. */
function sayClosed(number: number, problem: Seen['problem'], copyFor?: NoStore): void {
  close(number)
  say({
    type: 'seen',
    seen: closed(number, problem, copyFor),
  })
}

function close(number: number): void {
  const open = vaults.get(number)
  if (open) {
    open.keys.wipe()
    unload(open)
    open.key.fill(0)
  }
  vaults.delete(number)
}

/** Gives whether the page now knows of it. Any other error may pass. */
function sayProblem(number: number, error: unknown): boolean {
  const code = codeOf(error)
  switch (code) {
    case 'copyNewer':
    case 'copyDifferent':
    case 'olderThanMark':
    case 'missing':
      sayClosed(number, code)
      return true
    case 'NoVault':
      close(number)
      say({ type: 'gone', number })
      return true
    default:
      return false
  }
}

/** Whether a change is in memory that is not saved. */
function isChanged({ loaded }: Open): boolean {
  try {
    return loaded?.vault.needsSaving() ?? false
  }
  catch {
    // The core stopped.
    return true
  }
}

/** Runs a change on what is saved now, and saves the result. If that fails, nothing of it stays in memory. */
async function save<T>(number: number, change: (saving: Saving) => T | Promise<T>, isSync = false): Promise<T> {
  const open = openOf(number)
  // Also a second copy: on a full disk the store refuses, and otherwise this goes on with what is saved.
  let current = await loaded(number)
  const core = await loadCore()
  let given!: T
  let sealed: Saved | null = null
  let row!: Row
  let result: SaveResult
  try {
    result = await withStore(store => store.save(number, markOf(number), async (found) => {
      if (!found)
        throw new VaultError('NoVault')
      // Another page was faster, or this runs again.
      if (current.row.save.id !== found.save.id || isChanged(open)) {
        unload(open)
        current = {
          ...current,
          row: found,
          vault: openSaved(open, core, found),
        }
        open.loaded = current
        // Also if the change fails: the page then gets no other news of this.
        seeLoaded(number, current)
      }
      const { vault } = current
      const changes: Saving['changes'] = {}
      given = await change({ core, vault, found, store, changes })
      const { sealed: own, ...others } = changes
      sealed = own ?? (vault.needsSaving()
        ? vault.seal(found)
        : changes.row?.state
          ? { file: found.file, state: changes.row.state }
          : null)
      row = {
        ...found,
        ...sealed,
        kitId: vault.kit()?.id ?? null,
        ...changes.row,
      }
      return sealed || Object.keys(others).length
        ? { ...others, row }
        : null
    }))
  }
  catch (error) {
    if (!sayProblem(number, error) && isChanged(open)) {
      unload(open)
      // If this fails too, the next call tries it again.
      await load(number).catch(() => {})
    }
    throw error
  }

  // From here on, it is saved, whatever happens.
  const { mark } = result
  say({ type: 'mark', number, mark })
  if (mark.id !== current.row.save.id)
    // What is only in the row is never uploaded.
    channel.postMessage({ saved: number, id: mark.id, isSync: isSync || !sealed } satisfies Announced)
  try {
    if (sealed)
      current.vault.confirmSaved(sealed)
    open.loaded = {
      vault: current.vault,
      row: {
        ...row,
        save: { count: mark.count, id: mark.id },
      },
      copyFor: null,
      lacksLast: false,
      hasOldAccess: false,
      isSure: true,
      ...flagsOf(result),
    }
    seeLoaded(number, open.loaded)
  }
  catch {
    unload(open)
    await load(number).catch(() => {})
  }
  return given
}

/** For what another device has locked, whenever a key is given. If it fails, the next time does it. */
async function sealUnsealed(number: number): Promise<void> {
  try {
    const { vault, row } = await loaded(number)
    if (row.unsealed?.some(id => entryKeyOf(vault, id)))
      await save(number, sealLeft)
  }
  catch {}
}

/** The drafts of forms whose save has started. One that comes late would offer the form again after "Saved". */
const beingSaved = new Set<string>()

/** Only a form that was not saved may have a draft again. */
async function watchForm(draft: string, saving: Promise<FormAnswer>): Promise<FormAnswer> {
  beingSaved.add(draft)
  try {
    const answer = await saving
    if (answer.type !== 'saved')
      beingSaved.delete(draft)
    return answer
  }
  catch (error) {
    // `NoDraft`: an earlier save took it.
    if (codeOf(error) !== 'NoDraft')
      beingSaved.delete(draft)
    throw error
  }
}

function announce(number: number, { mark }: SaveResult): void {
  say({ type: 'mark', number, mark })
  channel.postMessage({ saved: number, id: mark.id } satisfies Announced)
}

/** A separate worker keeps this only while the user checks the preview. */
let prepared: ReturnType<typeof prepareRestore> | undefined
/** Of the extra lock, for a backup that is only shown */
const backupKeys = new Keys()

function backupToRead(): Source {
  if (!prepared || !('source' in prepared))
    throw new VaultError('NotOpen')
  return prepared.source
}

/** The key of all entries for one action. Only the JSON export also asks for passkeys. */
async function openLock(number: number, given: Typed | FromPasskey, withPasskeys = false): Promise<{ lock: Lock, passkeys?: ExportedPasskeys }> {
  const { vault, row } = await loaded(number)
  if ('passkey' in given) {
    if (withPasskeys)
      throw new VaultError('WrongCredential')
    return {
      lock: lockFrom(vault, row, given.passkey),
    }
  }
  const store = {
    copies: (number: number) => withStore(store => store.copies(number)),
  }
  return await approved({ found: row, store }, given, (approval) => {
    const lock = vault.openLock(approval)
    try {
      return withPasskeys
        ? {
            lock,
            passkeys: passkeysOf(vault, approval),
          }
        : { lock }
    }
    catch (error) {
      lock.wipe()
      throw error
    }
  })
}

async function locateHere(store: Store, id: string, missing?: number) {
  return await locate(store, id, await ask({ need: 'forgotten' }), missing === undefined
    ? undefined
    : { number: missing, core: await loadCore() })
}

async function saveNew(vault: Vault, restored?: { kitSaved: string | null }, target?: RestoreTarget, place?: Place, fresh?: Fresh) {
  const saved = vault.seal(null)
  const vaultId = vault.id()
  const kitId = vault.kit()?.id ?? null
  const row = (number: number) => ({
    ...saved,
    number,
    vaultId,
    deviceId: vault.device(),
    secretKey: vault.secretKey(),
    removedAt: null,
    passwordSet: 1,
    passwordId: crypto.randomUUID(),
    exported: null,
    kitId,
    kitSaved: restored?.kitSaved ?? null,
    sync: place && syncOf(vault, place),
    fresh,
  })
  let deleted = 0
  const { number, result } = await withStore(async (store) => {
    if (target) {
      const { number } = target
      const result = await store.settle({ ...target, row: null, verdict: 'missing' }, markOf(number), 'backup', async (copy) => {
        const here = await locateHere(store, vaultId.toHex(), number)
        if (!here || !('copy' in here) || here.copy !== target.copy)
          throw new VaultError('Changed')
        // Keep the surviving state for comparison under the restored keys, or leave it untouched.
        const rewritten = await rewriteCopies(vault, store, number, copy?.file ?? null)
        if (copy && !rewritten.changes.replaced)
          throw new VaultError('Damaged')
        deleted = rewritten.deleted
        const { copies, replaced } = rewritten.changes
        const files = [
          ...copies.map(({ file }) => file),
          replaced,
        ].filter(file => file !== null)
        return {
          ...rewritten.changes,
          row: {
            ...row(number),
            passwordSet: (copy?.passwordSet ?? 0) + 1,
            erasure: crypto.randomUUID(),
            unsealed: await unsealedIn(vault, files, () => store.drafts(number)),
          },
          drafts: {
            change: draft => reseal(vault, draft),
          },
        }
      })
      return { number, result }
    }
    return await store.create(() => ask({ need: 'lastNumber' }), async (number) => {
      // Under the lock of all new numbers: two pages may have opened the same file.
      if (restored && await locateHere(store, vaultId.toHex()))
        throw new VaultError('Changed')
      if (place && await isHere(store, vaultId.toHex()) !== null)
        throw new VaultError('Changed')
      return {
        row: row(number),
      }
    })
  })
  announce(number, result)
  return {
    number,
    deleted,
    hasOther: !!target?.copy,
    oldCopyLeft: result.oldCopyLeft,
    kitId,
    key: vault.sessionKey(),
  }
}

/** The same for joining, while the user types. */
let joining: Joining | undefined

/** The vault with this id that is here, unless another device removed this one from it. */
async function isHere(store: Store, vault: string): Promise<number | null> {
  const forgotten = await ask<number[]>({ need: 'forgotten' })
  for (const number of await store.numbers()) {
    const { row } = await store.read(number)
    if (row?.vaultId.toHex() === vault && row.removedAt === null && !row.state.removed && !forgotten.includes(number))
      return number
  }
  return null
}

// What the page can ask for.

const calls = {
  // Only what is saved waits for other changes of the vault, never a storage.
  ...syncCalls(
    number => change => inOrder([number], () => save(number, change, true)),
    job => ask<boolean>({ need: 'upload', job }).catch(() => false),
  ),

  /** Of every storage that a vault here uses, also one that is locked. `null`: a vault could not be read. */
  async addresses(): Promise<string[] | null> {
    return await withStore(async (store) => {
      const addresses = new Set<string>()
      for (const number of await store.numbers()) {
        const { row, copy, isDamaged } = await store.read(number)
        if (isDamaged || !(row ?? copy))
          return null
        for (const saved of [row, copy]) {
          for (const place of [saved?.sync, saved?.sync?.old, saved?.sync?.next]) {
            if (place)
              addresses.add(place.address)
          }
        }
      }
      return [...addresses]
    })
  },

  /** Of all vaults that are here. The page adds those that only a mark still knows. */
  async numbers(): Promise<{ numbers: number[], copyFor: NoStore | null }> {
    try {
      return { numbers: await withStore(store => store.numbers()), copyFor: null }
    }
    catch (error) {
      const code = codeOf(error)
      if (!isNoStore(code))
        throw error
      return { numbers: await secondCopyNumbers(), copyFor: code }
    }
  },

  /** After `CannotOpen`, as the first call of a new worker. */
  async tryAgain(): Promise<void> {
    isSecondTry = true
  },

  /** For a worker of its own. See `Vaults`. */
  replaceDatabase: (told: Loss[]) => replaceDatabase(keeper, told, step),

  /** Says what the page may know of a vault, unless it knows this save and its second copy already. */
  async look(number: number, id?: string): Promise<void> {
    await inOrder([number], async () => {
      const open = vaults.get(number)
      if (id && open?.loaded?.isSure && open.loaded.row.save.id === id)
        return
      try {
        if (open)
          await load(number)
        else
          see(number, await find(number), null)
      }
      catch (error) {
        const code = codeOf(error)
        // It has no second copy either.
        if (isNoStore(code))
          sayClosed(number, 'notShown', code)
        else if (!sayProblem(number, error))
          throw error
      }
    })
  },

  /**
   * For a worker of its own, which ends after this: hashing takes 64 MiB, and WebAssembly never gives memory
   * back. Gives the key that opens the vault. `shown`: for `passwordShown`, if that has something to do.
   */
  async key(number: number, typed: Typed | FromPasskey): Promise<{ key: Bytes, needsPassword: boolean, shown: string | null }> {
    try {
      const [{ row }, core] = await Promise.all([
        find(number),
        loadCore(),
      ])
      if ('passkey' in typed) {
        return {
          key: keyFrom(core, row, typed.passkey),
          needsPassword: false,
          shown: null,
        }
      }
      const isKit = 'kit' in typed
      const needsPassword = isKit && core.readKit(typed.kit) === 'normal'
      const { key, isOld } = await keyOf(core, row, typed, () => withStore(store => store.copies(number)))
      return {
        key,
        needsPassword,
        shown: !isKit && !isOld && row.oldAccess?.password
          ? row.passwordId
          : null,
      }
    }
    finally {
      wipe(typed)
    }
  },

  /** The passkey that unlocks this vault, also without its keys. */
  async passkey(number: number): Promise<Passkey | null> {
    const { row } = await find(number)
    const passkey = passkeyOf(row)
    return passkey
      ? { id: passkey.id, salt: passkey.salt, lockSalt: passkey.lockSalt }
      : null
  },

  /** For a worker of its own too. */
  async create({ name, device, password }: { name: string, device: string, password: Uint8Array }): Promise<{ number: number, key: Bytes }> {
    try {
      const core = await loadCore()
      const { vault } = core.createVault({
        password,
        setting: 'standard',
        vaultName: name,
        deviceName: device,
        kit: null,
        clock: CLOCK,
      })
      return await saveNew(vault)
    }
    finally {
      wipe(password)
    }
  },

  async locateBackup(file: Blob, missing?: number) {
    const id = (await loadCore()).readIds(await fileBytes(file)).vault.toHex()
    return await withStore(store => locateHere(store, id, missing))
  },

  async prepare(file: Blob, typed: Typed) {
    try {
      backupKeys.wipe()
      prepared = prepareRestore(await loadCore(), await fileBytes(file), typed)
      if ('source' in prepared)
        giveKeys(prepared.source, backupKeys)
      return prepared.preview
    }
    finally {
      wipe(typed)
    }
  },

  /** For a worker of its own, which ends after the vault is saved. */
  async prepareJoin(from: JoinFrom): Promise<JoinPreview & { here: number | null }> {
    try {
      joining?.wipe()
      joining = new Joining(await loadCore(), from)
      const { preview } = joining
      return {
        ...preview,
        here: preview.vault
          ? await withStore(store => isHere(store, preview.vault!))
          : null,
      }
    }
    finally {
      if (from.type === 'pairing')
        wipe(from)
    }
  },

  /** After an error, it can be called again with something else typed. */
  async join(typed: Typed, device: string) {
    try {
      if (!joining)
        throw new VaultError('NotOpen')
      const now = joining
      return await outcomeOf(async () => {
        let joined
        try {
          joined = await now.join(typed, device)
        }
        catch (error) {
          if (error instanceof UnreadFile)
            return { type: 'unread' as const, device: error.device }
          throw error
        }
        const { vault, reports, place } = joined
        try {
          const { number, key } = await saveNew(vault, undefined, undefined, place)
          now.wipe()
          return {
            type: 'joined' as const,
            number,
            key,
            reports,
          }
        }
        catch (error) {
          const here = codeOf(error) === 'Changed'
            ? await withStore(store => isHere(store, vault.id().toHex()))
            : null
          if (here === null)
            throw error
          return { type: 'here' as const, number: here }
        }
      })
    }
    finally {
      wipe(typed)
    }
  },

  async showBackup(id: string, field?: HistoryField) {
    const source = backupToRead()
    if (field !== undefined)
      return shows.secret(source, id, field)
    // There is no code of a copy, or of an entry in the trash.
    return 'code' in source && source.list().some(entry => entry.id.toHex() === id && entry.inTrash === null)
      ? shows.code(source, id)
      : shows.secret(source, id, 'otp')
  },

  async backupVersions(id: string) {
    return shows.versions(backupToRead(), id)
  },

  async backupVersion(id: string, field: HistoryField, version: string) {
    return shows.version(backupToRead(), id, field, version)
  },

  /** For its entries with the extra lock, until `closeBackupLock`. */
  async openBackupLock(typed: Typed): Promise<void> {
    try {
      if (!prepared || !('source' in prepared))
        throw new VaultError('NotOpen')
      backupKeys.holdAll((await loadCore()).openLock({
        file: prepared.file,
        credential: credentialOf(typed),
      }))
    }
    finally {
      wipe(typed)
    }
  },

  async closeBackupLock(): Promise<void> {
    backupKeys.wipe()
  },

  /** For one that is too full to restore */
  async copyBackup(options: CopyOptions): Promise<CopiedEntries & { number: number, key: Bytes }> {
    try {
      const { vault, ...copied } = copyVault(await loadCore(), null, backupToRead(), options)
      return {
        ...copied,
        ...await saveNew(vault),
      }
    }
    finally {
      wipe(options)
    }
  },

  async restoreBackup(device: string, password?: Uint8Array, target?: RestoreTarget) {
    try {
      if (!prepared)
        throw new VaultError('NotOpen')
      if ('source' in prepared)
        throw new VaultError('ReadOnly')
      const { vault, preview } = prepared
      vault.renameDevice(device)
      if (preview.needsPassword) {
        if (!password)
          throw new VaultError('PasswordRequired')
        vault.changePassword({
          credential: { type: 'kit', code: prepared.kit! },
        }, password, 'standard')
      }
      return {
        ...await saveNew(vault, { kitSaved: prepared.kitSaved ?? null }, target),
        notRemoved: prepared.notRemoved,
      }
    }
    finally {
      wipe(password)
    }
  },

  /** Of a vault with this verdict. Only reads. */
  async storeProblem(number: number, problem: Problem) {
    // Before the rest: see `compareSaves`.
    const mark = await markOf(number)()
    return await withStore(async (store) => {
      const { row, copy, isDamaged } = await store.read(number)
      const { copies, isDamaged: isCopyDamaged } = row || copy
        ? { copies: [], isDamaged: false }
        : await readableCopies(await loadCore(), store, number)
      return {
        ...problemOf(problem, row, copy, mark, {
          earlier: copies[0]?.savedAt ?? null,
          isDamaged: isDamaged || isCopyDamaged,
        }),
        choice: choiceOf(number, problem, { row, copy }),
      }
    })
  },

  /** For opening it like a backup, if nothing else is left of a vault. */
  async earlierCopy(number: number) {
    const core = await loadCore()
    const { copies: [newest] } = await withStore(store => readableCopies(core, store, number))
    return newest ?? null
  },

  async forget(number: number) {
    await withStore(store => store.forget(number, markOf(number), () => ask({ need: 'forget', number })))
    channel.postMessage({ saved: number } satisfies Announced)
  },

  /** Works without the keys, like all others up to `datesOf`. */
  async doubtExport(number: number): Promise<void> {
    announce(number, await withStore(store => doubtExport(store, number, markOf(number))))
  },

  async removeVault(number: number): Promise<void> {
    announce(number, await withStore(store => removeVault(store, number, markOf(number))))
  },

  async putBack(number: number): Promise<{ number: number, file: Bytes } | null> {
    const { result, inUse } = await withStore(store =>
      putBack(store, number, markOf(number), () => ask({ need: 'forgotten' })))
    announce(number, result)
    return inUse
  },

  async deleteForGood(number: number): Promise<void> {
    await withStore(store => startErasing(store, number, markOf(number), () => ask({ need: 'forget', number, erase: true })))
    await calls.erase(number)
  },

  /** The second part of `deleteForGood`, also for one that was cut off. */
  async erase(number: number): Promise<void> {
    await withStore(store => store.erase(number))
    await ask({ need: 'erased', number })
    channel.postMessage({ saved: number } satisfies Announced)
  },

  async removedVaults() {
    const forgotten = await ask<number[]>({ need: 'forgotten' })
    return await withStore(store => removedVaults(store, forgotten))
  },

  async datesOf(number: number) {
    return await withStore(store => datesOf(store, number))
  },

  // The keys of the extra lock: each of these after everything that was asked before it, which can need them.

  /** For one entry, until `closeEntry`. */
  async openEntry(number: number, id: string, given: Typed | FromPasskey): Promise<void> {
    try {
      await inOrder([number], async () => {
        const { lock } = await openLock(number, given)
        openOf(number).keys.holdEntry(id, lock)
        await sealUnsealed(number)
      })
    }
    finally {
      wipe(given)
    }
  },

  async closeEntry(number: number, id: string): Promise<void> {
    await inOrder([number], async () => vaults.get(number)?.keys.dropEntry(id))
  },

  /** For all entries, until `closeAll`. */
  async openAll(number: number, given: Typed | FromPasskey, withPasskeys: boolean): Promise<void> {
    try {
      await inOrder([number], async () => {
        const { lock, passkeys } = await openLock(number, given, withPasskeys)
        openOf(number).keys.holdAll(lock, passkeys)
        await sealUnsealed(number)
      })
    }
    finally {
      wipe(given)
    }
  },

  async closeAll(number: number): Promise<void> {
    await inOrder([number], async () => vaults.get(number)?.keys.dropAll())
  },

  /**
   * For a worker of its own, or for the one that has the key of the entries with the extra lock. If it ends early, there
   * is a whole new vault or none.
   */
  async copyToNew(from: CopySource, options: CopyOptions): Promise<CopiedEntries & { number: number, key: Bytes, mark: Bytes | null }> {
    try {
      return await inOrder([from.number], async () => {
        const core = await loadCore()
        const { row } = await find(from.number)
        const credential = { type: 'sessionKey', key: from.key } as const
        const file = from.file
          ? await fileBytes(from.file)
          : row.file
        const source = from.file
          ? core.openBackup({ file, credential })
          : unlock(core, row, credential)
        let vault: Vault | undefined
        try {
          /** Sealed by the old vault, for `changedSince` */
          let mark: Bytes | null = null
          if ('markOf' in source) {
            const plain = source.markOf(file)
            mark = source.sealLocal(row.deviceId, 'draft', plain)
            plain.fill(0)
          }
          const open = vaults.get(from.number)
          if (open)
            giveKeys(source, open.keys)
          const { vault: made, ...copied } = copyVault(core, { file, secretKey: row.secretKey }, source, options)
          vault = made
          const { number, key } = await saveNew(vault, undefined, undefined, undefined, mark
            ? {
                from: from.number,
                storage: row.sync?.type ?? null,
                mark,
                ids: vault.list().filter(({ inTrash }) => inTrash === null).map(({ id }) => id.toHex()),
                done: [],
                refused: copied.refused.length,
                hasUnknown: copied.hasUnknown,
              }
            : undefined)
          return { ...copied, number, key, mark }
        }
        finally {
          // The worker can live on.
          vault?.lock()
          if ('wipe' in source)
            source.wipe()
          else
            source.lock()
        }
      })
    }
    finally {
      wipe([from, options])
    }
  },

  async keepDatabase(choice: Choice): Promise<Settled> {
    const { number } = choice
    let earlier: string | null = null
    const result = await withStore(store => store.settle(choice, markOf(number), 'row', async (row, other) => {
      earlier = other && !isSame(other.file, row.file)
        ? copyId(other)
        : null
      return {
        // The user may have turned the passkey off since.
        row: { ...row, passkey: undefined },
      }
    }))
    announce(number, result)
    return {
      deleted: 0,
      other: earlier,
      oldCopyLeft: result.oldCopyLeft,
      notRemoved: [],
    }
  },

  async takeSecondCopy(choice: Choice, typed: Typed) {
    const { number } = choice
    try {
      const core = await loadCore()
      let recovered!: Awaited<ReturnType<typeof recover>>
      const result = await withStore(store => store.settle(choice, markOf(number), 'copy', async (taken, other) => {
        recovered = await recover(core, store, taken, other, typed)
        return recovered.save
      }))
      announce(number, result)
      const { key, needsPassword, deleted, other, notRemoved } = recovered
      return {
        key,
        needsPassword,
        deleted,
        other,
        oldCopyLeft: result.oldCopyLeft,
        notRemoved,
      }
    }
    finally {
      wipe(typed)
    }
  },

  async open(number: number, key: Uint8Array): Promise<void> {
    await inOrder([number], async () => {
      close(number)
      vaults.set(number, {
        key,
        loaded: null,
        keys: new Keys(),
      })
      try {
        await load(number)
      }
      catch (error) {
        close(number)
        throw error
      }
    })
  },

  /**
   * See `sync/saved-logins.ts`. At once, beside other changes: a sync waits for the login. `null`: the vault is not open,
   * or the login is for an earlier id of this device.
   */
  async sealLogin(number: number, plain: Uint8Array): Promise<Bytes | null> {
    try {
      const vault = vaults.get(number)?.loaded?.vault
      return vault?.sealLocal(vault.device(), 'storage', plain) ?? null
    }
    finally {
      wipe(plain)
    }
  },
  async openLogin(number: number, sealed: Uint8Array): Promise<Bytes | null> {
    const vault = vaults.get(number)?.loaded?.vault
    try {
      return vault?.openLocal(vault.device(), 'storage', sealed) ?? null
    }
    catch (error) {
      if (codeOf(error) !== 'Damaged')
        throw error
      return null
    }
  },

  async run(number: number, name: keyof Operations, args: unknown[]): Promise<unknown> {
    if (name === 'putDraft' && beingSaved.has((args[0] as FormState).draft))
      throw new VaultError('NoDraft')
    try {
      const running = inOrder([number], async () => {
        if (isShow(name)) {
          const show = shows[name] as (vault: Vault, ...args: unknown[]) => unknown
          return show((await loaded(number)).vault, ...args)
        }
        if (isDrafting(name)) {
          const draft = drafts[name] as (drafting: Drafting, ...args: unknown[]) => unknown
          return await withLatest(number, ({ vault, row }) =>
            withStore(async store => await draft({
              vault,
              number,
              erasure: row.erasure,
              store,
            }, ...args)))
        }
        const edit = edits[name] as (saving: Saving, ...args: unknown[]) => unknown
        return await save(number, saving => edit(saving, ...args))
      })
      return name === 'saveForm'
        ? await watchForm((args[0] as Form).draft, running as Promise<FormAnswer>)
        : await running
    }
    finally {
      wipe(args)
    }
  },

  /**
   * See `Vaults.move`. If this ends in between, or another page saved something else here after they were copied,
   * the entries are in both vaults. A failure after the first save is no error: the entries were copied. An entry with the
   * extra lock needs the keys of both vaults, or this gives `Locked`.
   */
  async move(from: number, to: number, ids: string[]): Promise<{ moved: string[], refused: string[], damaged: string[], conflicts: string[], hasUnknown: boolean }> {
    return await inOrder([from, to], async () => {
      // As it is saved now
      const source = await load(from)
      if (source.vault.isReadOnly() || source.vault.isRemoved())
        throw new VaultError('ReadOnly')
      const hasUnknown = source.vault.hasUnknownOutsideEntries()
      const copied = await save(to, ({ vault }) =>
        source.vault.copyTo(vault, ids.map(id => Uint8Array.fromHex(id)), false, false, {
          here: lockOf(source.vault),
          there: lockOf(vault),
        }))
      const refused = copied.refused.map(id => id.toHex())
      // The next save can end this vault object.
      const damaged = source.vault.list().filter(entry => isKnown(entry) && refused.includes(entry.id.toHex())).map(({ id }) => id.toHex())
      const moved = await save(from, ({ vault, found }) => {
        if (found.state.file.toHex() !== source.row.state.file.toHex())
          return []
        copied.entries.forEach(({ from }) => vault.trash(from))
        return copied.entries.map(({ from }) => from.toHex())
      }).catch(() => [])
      return {
        moved,
        refused,
        damaged,
        conflicts: copied.conflicts.map(id => id.toHex()),
        hasUnknown,
      }
    })
  },

  /**
   * Whether a save was done whose worker was ended before it answered. Only the lock of the vault makes this
   * certain: the ended worker can still run for a moment, and keeps the lock until its save is over.
   */
  async decide(number: number, proof: Proof): Promise<boolean | null> {
    let isSaved: boolean | null = null
    const { mark } = await withStore(store => store.save(number, markOf(number), async (found) => {
      if (!found) {
        isSaved = null
      }
      else if ('draft' in proof) {
        isSaved = !(await store.drafts(number)).some(({ id }) => id === proof.draft)
      }
      else if (found.passwordId === proof.passwordId) {
        isSaved = true
      }
      else {
        isSaved = found.passwordSet === proof.passwordSet
          ? false
          : null
      }
      return null
    }))
    say({ type: 'mark', number, mark })
    return isSaved
  },
}

export type Calls = typeof calls

/** Starts the worker. Only the tests give a step. */
export function serve(testStep?: Step): void {
  step = testStep
  addEventListener('message', async ({ data: { id, name, args } }: MessageEvent<Asked>) => {
    try {
      const call = calls[name] as (...args: unknown[]) => Promise<unknown>
      const result = await call(...args)
      say({
        type: 'answer',
        id,
        result,
      })
      // The page has its own copy of the kit now.
      if (name === 'run' && args[1] === 'newKit')
        wipe(result)
    }
    catch (error) {
      const code = codeOf(error)
      // Every vault in it is gone, and so are the keys. The next call for one opens it again.
      if (code === 'CoreStopped') {
        for (const open of vaults.values()) {
          open.keys.wipe()
          unload(open)
        }
        backupKeys.wipe()
      }
      say({ type: 'error', id, code })
    }
  })
}
