import type { Mark, Verdict } from '@local/app/store/compare'
import type { Draft, Place } from '@local/app/store/database'
import type { Changes, DatabaseState, Keeper, Loss, SaveResult, Store } from '@local/app/store/save'
import type { Row } from '@local/app/store/second'
import type * as Marks from '@local/app/vault/marks'
import type { KitKind } from '@y3p/core'
import { compareSaves } from '@local/app/store/compare'
import { choiceOf, openStore, replaceDatabase } from '@local/app/store/save'
import { readFiles, readSecondCopy, secondCopyNumbers } from '@local/app/store/second'
import { fileOf, namesIn, rowOf } from '@local/app/store/testing'
import { loadCore, toUtf8 } from '@y3p/core'
import { step, stops } from './steps'

// What the worker of a page does with the store, for the browser tests. All of it is JSON. A vault is a list
// of names here, and as large as a real one with 1,000 entries. Errors become their code.

export const SIZE = 230_000

/** What a state has in it. */
export interface State {
  count: number
  names: string[]
  passwordSet: number
}

export interface Saved {
  count: number
  secondCopy: SaveResult['secondCopy']
  oldCopyLeft: boolean
}

/** Asks the page, which has `chrome.storage.local`. */
function ask<T>(message: object): Promise<T> {
  const { port1, port2 } = new MessageChannel()
  return new Promise((resolve) => {
    port1.onmessage = ({ data }) => resolve(data)
    postMessage(message, {
      transfer: [port2],
    })
  })
}

const markOf = (number: number): Promise<Mark | null> => ask({ read: `mark-${number}` })
const writeMark = (number: number, value: Mark | null): Promise<void> => ask({ write: `mark-${number}`, value })

/** The same functions as in a page of the app. */
const inPage = <T>(call: keyof typeof Marks, ...args: unknown[]): Promise<T> => ask({ call, args })

const keeper: Keeper = {
  state: () => inPage('databaseState'),
  mark: number => markOf(number),
  numbers: async () => ({
    marked: await inPage('markedNumbers'),
    forgotten: await inPage('forgottenNumbers'),
  }),
  begin: () => inPage('beginDatabase'),
  use: place => inPage('useDatabase', place),
  end: () => inPage('endOldDatabase'),
}

function stateOf({ save, file, passwordSet }: Row): State {
  return {
    count: save.count,
    names: namesIn(file),
    passwordSet,
  }
}

function drafts(ids: string[]): Draft[] {
  return ids.map(id => ({
    id,
    device: new Uint8Array(16).fill(2),
    savedAt: 5,
    sealed: new Uint8Array(100).fill(6),
  }))
}

let store: Store

async function codeOf<T>(run: Promise<T>): Promise<T | string> {
  try {
    return await run
  }
  catch (error) {
    return (error as { code?: string }).code ?? String(error)
  }
}

async function finish(number: number, saving: Promise<SaveResult>, keepsMark = true): Promise<Saved | string> {
  return await codeOf((async () => {
    const { mark, secondCopy, oldCopyLeft } = await saving
    if (keepsMark)
      await writeMark(number, mark)
    return { count: mark.count, secondCopy, oldCopyLeft }
  })())
}

export interface Edit {
  number?: number
  /** The page closed before it wrote the mark. */
  withoutMark?: boolean
  /** With a new password, or with other parts of `Changes`. */
  password?: boolean
  removedAt?: number | null
  /** Something was erased for good. */
  erasure?: string
  /** An old password still opens this earlier copy. */
  oldAccess?: Row['oldAccess']
  replaced?: null
  before?: Changes['before']
  dropDrafts?: string[]
  putDrafts?: string[]
  /** Writes these again with this name in them, or deletes all of them. */
  copies?: string | null
}

async function changesOf(row: Row, names: string[], edit: Edit): Promise<Changes> {
  const { password, replaced, before, dropDrafts, putDrafts, copies, removedAt = row.removedAt, erasure = row.erasure, oldAccess = row.oldAccess } = edit
  const earlier = copies === undefined
    ? []
    : await store.copies(row.number)
  return {
    row: {
      ...row,
      file: fileOf([
        ...namesIn(row.file),
        ...names,
      ], SIZE),
      passwordSet: row.passwordSet + Number(password ?? false),
      removedAt,
      erasure,
      oldAccess,
    },
    ...(replaced === null && { replaced }),
    before,
    bothCopies: password,
    drafts: {
      drop: dropDrafts,
      put: drafts(putDrafts ?? []),
    },
    copies: earlier.map(({ id, file }) => ({
      id,
      file: file && copies
        ? fileOf([copies])
        : null,
    })),
  }
}

export const storeTests = {
  /** Where the vaults are now. Without a place, it does what the vault worker does. */
  async open(place?: Place): Promise<string> {
    return await codeOf((async () => {
      const state = await keeper.state()
      store = await openStore(place ?? state.place, state.hasOld ? keeper : undefined, step)
      if (!place && state.hasFailed)
        await inPage('databaseOpened')
      return 'open'
    })())
  },

  state: () => keeper.state(),
  /** Two workers could not open it. `isAgain`: nor in an earlier run of Chrome. */
  async stopTrying(isAgain = false): Promise<DatabaseState['stopped']> {
    if (isAgain)
      await ask({ write: 'hasFailed', value: true })
    await inPage('stopDatabase', (await keeper.state()).place)
    return (await keeper.state()).stopped
  },
  /** The button. Gives the place after it, where the store is open then. */
  async replace(told: Loss[] = []): Promise<Place | string> {
    return await codeOf((async () => {
      await replaceDatabase(keeper, told, step)
      const { place, hasOld } = await keeper.state()
      store = await openStore(place, hasOld ? keeper : undefined)
      return place
    })())
  },

  /** As if there had been a later save, which is nowhere. */
  async expectMore(number: number): Promise<void> {
    const mark = (await markOf(number))!
    await writeMark(number, { ...mark, count: mark.count + 1 })
  },

  /** The names of the databases that are there. */
  async databases(): Promise<string[]> {
    const names = (await indexedDB.databases()).map(({ name }) => `default ${name}`)
    return [
      ...names,
      ...(await navigator.storageBuckets.keys()).map(name => `bucket ${name}`),
    ].sort()
  },

  ...stops,

  async create(name: string, lastNumber = 0, vaultId = 1): Promise<number | string> {
    return await codeOf(store.create(async () => lastNumber, async number => ({
      row: {
        ...rowOf(),
        number,
        vaultId: new Uint8Array(16).fill(vaultId),
        file: fileOf([name], SIZE),
      },
    })).then(async ({ number, result }) => {
      await writeMark(number, result.mark)
      return number
    }))
  },

  /** As the vault worker does: the change is made again on what is saved now. */
  async add(name: string, edit: Edit = {}): Promise<Saved | string> {
    const { number = 1, withoutMark } = edit
    return await finish(number, store.save(number, () => markOf(number), async found =>
      found && await changesOf(found, [name], edit)), !withoutMark)
  },

  /** Saves something else than the file, such as `exported`. */
  async confirmKit(id: string, number = 1): Promise<Saved | string> {
    return await finish(number, store.save(number, () => markOf(number), async found =>
      found && {
        row: { ...found, kitSaved: id },
      }))
  },

  /** Of a vault that the app made. */
  async remove(number: number): Promise<Saved | string> {
    return await finish(number, store.save(number, () => markOf(number), async found =>
      found && {
        row: { ...found, removedAt: 1 },
      }))
  },

  /** What a page does when it opens a vault. */
  async start(number = 1): Promise<Saved | string> {
    return await finish(number, store.save(number, () => markOf(number), async () => null))
  },

  async settle(seen: Verdict, take: 'row' | 'copy', edit: Edit = {}, number = 1): Promise<Saved | string> {
    return await finish(number, store.settle(choiceOf(number, seen, await store.read(number)), () => markOf(number), take, async (taken, other) =>
      await changesOf(taken, [`took ${take}, not ${other
        ? namesIn(other.file).at(-1)
        : 'anything'}`], edit)))
  },

  /** Without the lock, as a page that opens. */
  async look(number = 1): Promise<{ verdict: Verdict, row: State | null, copy: State | null }> {
    const mark = await markOf(number)
    const { row, copy } = await store.read(number)
    return {
      verdict: compareSaves(row, copy, mark),
      row: row && stateOf(row),
      copy: copy && stateOf(copy),
    }
  },

  /** Everything of a vault that is on this device. */
  async everything(number = 1): Promise<{ row: State | null, files: (State | null)[], copies: { names: string[] | null, before: string | null }[], drafts: string[] }> {
    const { row } = await store.read(number)
    const files = await readFiles(number)
    const drafts = await store.drafts(number)
    // Last: if this closes the database, only its own answer says so.
    const copies = await store.copies(number)
    return {
      row: row && stateOf(row),
      files: files.map(({ row }) => row && stateOf(row)),
      copies: copies.map(({ file, before }) => ({
        names: file && namesIn(file),
        before,
      })),
      drafts: drafts.map(({ id }) => id),
    }
  },

  /** What each earlier copy is from before, in the order of the saves. */
  async befores(number: number): Promise<(string | null)[]> {
    return (await store.copies(number)).map(({ before }) => before)
  },

  /** When what is saved now was saved, and each earlier copy. */
  async dates(number: number): Promise<{ row: number, copies: number[] }> {
    const { row } = await store.read(number)
    const copies = await store.copies(number)
    return {
      row: row!.savedAt,
      copies: copies.map(({ savedAt }) => savedAt),
    }
  },

  /** A real vault with a recovery kit, whose code this gives. The app cannot make kits yet. */
  async createWithKit(kind: KitKind, password: string): Promise<{ number: number, code: string }> {
    const core = await loadCore()
    const { vault, kit } = core.createVault({
      password: toUtf8(password),
      setting: 'standard',
      vaultName: `With a ${kind} kit`,
      deviceName: 'Laptop',
      kit: kind,
      clock: { storageMs: null, jumpedMs: 0n },
    })
    const { number } = await store.create(async () => 0, async number => ({
      row: {
        ...rowOf(),
        ...vault.seal(null),
        number,
        vaultId: vault.id(),
        deviceId: vault.device(),
        secretKey: vault.secretKey(),
      },
    }))
    return { number, code: kit!.code }
  },

  /** A file with contents that only a test can make, as the vault of this device */
  async createFrom(file: string, key: string): Promise<number> {
    const { vault } = (await loadCore()).restoreBackup({
      file: Uint8Array.fromBase64(file),
      credential: {
        type: 'sessionKey',
        key: Uint8Array.fromBase64(key),
      },
      deviceName: 'Laptop',
      clock: { storageMs: null, jumpedMs: 0n },
    })
    const { number } = await store.create(async () => 0, async number => ({
      row: {
        ...rowOf(),
        ...vault.seal(null),
        number,
        vaultId: vault.id(),
        deviceId: vault.device(),
        secretKey: vault.secretKey(),
      },
    }))
    return number
  },

  /** The values of the password of an entry in a real vault, the newest first. */
  async versions(number: number, key: string, id: string): Promise<string[]> {
    const core = await loadCore()
    const { row } = await store.read(number)
    const { vaultId, deviceId } = row!
    const vault = core.unlock({
      saved: row!,
      vaultId,
      deviceId,
      credential: {
        type: 'sessionKey',
        key: Uint8Array.fromHex(key),
      },
      clock: { storageMs: null, jumpedMs: 0n },
    })
    const versions = vault.reveal(Uint8Array.fromHex(id), 'password')
    vault.lock()
    return versions.map(({ value }) => value)
  },

  /** Both without a store. */
  async secondCopy(number = 1): Promise<State | null> {
    const row = await readSecondCopy(number)
    return row && stateOf(row)
  },
  secondCopyNumbers: () => secondCopyNumbers(),

  numbers: () => store.numbers(),
  putDraft: (id: string, number = 1, erasure?: string) => codeOf(store.putDraft(number, erasure, drafts([id])[0]!).then(() => 'put')),
  dropDraft: (id: string, number = 1) => codeOf(store.dropDraft(number, id).then(() => 'dropped')),
  erase: (number = 1) => codeOf(store.erase(number).then(() => 'erased')),
  /** `deleteForGood` removes it before it calls `erase`. */
  forgetMark: (number = 1) => writeMark(number, null),
}
