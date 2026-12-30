import type { Bytes } from '@y3p/core'
import type { Mark, Problem, Verdict } from './compare'
import type { CopyInfo, EarlierCopy } from './copies'
import type { Draft, Place } from './database'
import type { CopyFile, Row, SecondCopy, Step } from './second'
import { isSame } from '../bytes'
import { compareSaves, isAhead, markOf } from './compare'
import { keep } from './copies'
import { changeDrafts, isSamePlace, keyOf, openDatabase, otherPlaces, rangeOf, readCopies, readCopyInfos, readDrafts, readNumbers, readPresent, readRow, removeOthers, write } from './database'
import { StoreError } from './error'
import { copyId, eraseFiles, hasOldState, newestOf, numbersOfFiles, pack, readFiles, writeSecond } from './second'

/**
 * Saves vaults: in the database, and then a second copy in two files. Only for dedicated workers, because
 * nothing else can write these files safely. It has no platform, so the page keeps the mark of
 * each vault and the place of the database, and gives them to it.
 */
export interface Store {
  /**
   * Without the lock. The page reads its mark before that. A verdict from this other than `fine` and
   * `copyBehind` counts only if `save` gives the same, with a `change` that answers `null`. `isDamaged`: there
   * is also something that cannot be read.
   */
  read: (number: number) => Promise<{ row: Row | null, copy: Row | null, isDamaged: boolean }>
  /** Check again under the vault lock before forgetting a number. Leave unreadable files alone. */
  forget: (number: number, mark: () => Promise<Mark | null>, remove: () => Promise<void>) => Promise<void>
  /** In the database and the files. */
  numbers: () => Promise<number[]>
  /**
   * A new vault. Its number is above all that are here, and above `lastNumber`: the greatest that the page
   * has ever seen, also in a mark. `make` answers with that number in the row.
   */
  create: (lastNumber: () => Promise<number>, make: (number: number) => Promise<Changes>) => Promise<{ number: number, result: SaveResult }>
  /**
   * Under the vault's lock. `change` gets what is saved and gives what to save, or `null`. For `null`, only
   * what the second copy lacks is written: pages do this at every opening. `found` is `null` if nothing is
   * saved, as after an `erase` in another page. `limit`: how long to wait for the lock, in milliseconds.
   */
  save: (number: number, mark: () => Promise<Mark | null>, change: (found: Row | null) => Promise<Changes | null>, limit?: number) => Promise<SaveResult>
  /**
   * After the user has chosen. Throws if the verdict or either save changed. `other` is the state that was not
   * taken, if there is one. For a backup of a missing row, archive the surviving copy instead: `taken`, which is
   * `null` if only earlier copies survived.
   */
  settle: <T extends Take>(seen: Choice, mark: () => Promise<Mark | null>, take: T, change: (taken: Taken<T>, other: Row | null) => Promise<Changes>) => Promise<SaveResult>
  /** In the order of the saves. With a new password, also delete those that cannot be read: they have no `file`. */
  copies: (number: number) => Promise<EarlierCopy[]>
  drafts: (number: number) => Promise<Draft[]>
  /**
   * One transaction, without the lock and without a new `save`. Throws `NoVault` for a removed vault too.
   * `erasure` is that of the row that the draft was made with. Throws `Changed` if there is another one now: the
   * draft could have what was erased since.
   */
  putDraft: (number: number, erasure: string | undefined, draft: Draft) => Promise<void>
  dropDraft: (number: number, id: string) => Promise<void>
  /** Everything of the vault, for good. The page removes the mark first. */
  erase: (number: number) => Promise<void>
}

type Take = 'row' | 'copy' | 'backup'
type Taken<T extends Take> = T extends 'backup'
  ? Row | null
  : Row

export interface Choice {
  number: number
  verdict: Verdict
  row: string | null
  copy: string | null
}

export function choiceOf(number: number, verdict: Verdict, { row, copy }: { row: Row | null, copy: Row | null }): Choice {
  return {
    number,
    verdict,
    row: row?.save.id ?? null,
    copy: copy?.save.id ?? null,
  }
}

export interface Changes {
  row: Omit<Row, 'save' | 'savedAt' | 'bothFrom'>
  /** What to keep of the replaced file as an earlier copy: itself if left out, this file instead, or nothing. */
  replaced?: Bytes | null
  /** If this save is a restore or a large import. */
  before?: 'restore' | 'import'
  /** The id of the earlier copy that something was taken from. It stays. */
  source?: string
  drafts?: { drop?: string[], put?: Draft[], /** `null` deletes it. */ change?: (draft: Draft) => Draft | null }
  /** Earlier copies to write again, or to delete with `null`. Read them inside `change`, so that none is new. */
  copies?: { id: string, file: Bytes | null }[]
  /** For a new password or kit, and for erased earlier copies: no older second copy may stay. */
  bothCopies?: boolean
}

export interface SaveResult {
  /** For the page to keep. */
  mark: Mark
  /** `failed`: the vault is saved, but its second copy is not up to date. */
  secondCopy: SecondCopy
  /** A state from before the last `bothCopies` or `settle` is still on this device, perhaps with an old password or an erased secret. */
  oldCopyLeft: boolean
}

/** What the page keeps about the database: see `vault/marks.ts`. */
export interface DatabaseState {
  place: Place
  /** Another database may still be there: one that was given up, or that was not made to the end. */
  hasOld: boolean
  /** It did not open the last time that anybody tried, perhaps in an earlier run of Chrome. */
  hasFailed: boolean
  /**
   * It did not open in this run of Chrome, so nobody tries it again. `restart`: Chrome has to start again first.
   * `replace`: that did not help, so the user can have a new one made.
   */
  stopped: 'restart' | 'replace' | null
}

/** What of a vault goes with a database that does not open: all, the last change, or that an old password or kit opens it. */
export interface Loss {
  type: 'notShown' | 'lacksLast' | 'oldAccess'
  number: number
}

/** `row`: the second copy. */
function lossOf(row: Row | null, mark: Mark | null): Loss['type'][] {
  if (!row)
    return ['notShown']
  return [
    ...compareSaves(row, null, mark) === 'olderThanMark'
      ? ['lacksLast' as const]
      : [],
    ...row.oldAccess
      ? ['oldAccess' as const]
      : [],
  ]
}

export interface Keeper {
  state: () => Promise<DatabaseState>
  mark: (number: number) => Promise<Mark | null>
  /** Those with a mark, and those that nobody may see again. */
  numbers: () => Promise<{ marked: number[], forgotten: number[] }>
  /** Before another database is made. */
  begin: () => Promise<void>
  /** The vaults are here from now on, and this one opens. */
  use: (place: Place) => Promise<void>
  /** No other database is left. */
  end: () => Promise<void>
}

/** In milliseconds. A frozen page can hold a lock for ever. */
const LOCK_LIMIT = 5000
/** For the lock `place`: each place that does not open takes 2 seconds. */
const PLACE_LIMIT = 30_000

async function locked<T>(name: string, run: () => Promise<T>, limit = LOCK_LIMIT): Promise<T> {
  let hasLock = false
  try {
    return await navigator.locks.request(name, {
      signal: AbortSignal.timeout(limit),
    }, () => {
      hasLock = true
      return run()
    })
  }
  catch (error) {
    throw hasLock
      ? error
      : new StoreError('Busy', { cause: error })
  }
}

const lockOf = (number: number): string => `vault-${number}`

interface Found {
  verdict: Verdict
  row: Row | null
  copy: Row | null
  files: CopyFile[]
  /** The greatest count that is known. */
  count: number
}

async function findIn(db: IDBDatabase, number: number, mark: () => Promise<Mark | null>): Promise<Found> {
  // In this order: see `compareSaves`.
  const known = await mark()
  const files = await readFiles(number)
  const { row, damaged } = await readRow(db, number)
  const copy = newestOf(files)?.row ?? null
  const isLost = !row && (damaged || files.some(({ exists }) => exists))
  return {
    verdict: isLost
      ? 'missing'
      : compareSaves(row, copy, known),
    row,
    copy,
    files,
    count: Math.max(0, ...[row?.save, copy?.save, known].map(save => save?.count ?? 0)),
  }
}

const isWhole = (verdict: Verdict): verdict is Exclude<Verdict, Problem> => verdict === 'fine' || verdict === 'copyBehind'

class DatabaseStore implements Store {
  /** `left`: whether another database is still there, which can open with an old password. */
  constructor(
    private readonly db: IDBDatabase,
    private readonly left: boolean,
    private readonly step?: Step,
  ) {}

  async read(number: number): Promise<{ row: Row | null, copy: Row | null, isDamaged: boolean }> {
    const files = await readFiles(number)
    const { row, damaged } = await readRow(this.db, number)
    return {
      row,
      copy: newestOf(files)?.row ?? null,
      isDamaged: damaged || files.some(({ exists, row }) => exists && !row),
    }
  }

  async forget(number: number, mark: () => Promise<Mark | null>, remove: () => Promise<void>): Promise<void> {
    await locked(lockOf(number), async () => {
      const found = await this.#find(number, mark)
      if (found.verdict !== 'missing' || found.copy)
        throw new StoreError('Changed')
      await remove()
    })
  }

  async numbers(): Promise<number[]> {
    const numbers = new Set([
      ...await readNumbers(this.db),
      ...await numbersOfFiles(),
    ])
    return [...numbers].sort((a, b) => a - b)
  }

  async create(lastNumber: () => Promise<number>, make: (number: number) => Promise<Changes>): Promise<{ number: number, result: SaveResult }> {
    return await locked('vaults', async () => {
      const number = Math.max(await lastNumber(), ...await this.numbers()) + 1
      const result = await this.save(number, async () => null, () => make(number))
      return { number, result }
    })
  }

  async save(number: number, mark: () => Promise<Mark | null>, change: (found: Row | null) => Promise<Changes | null>, limit?: number): Promise<SaveResult> {
    return await locked(lockOf(number), async () => {
      const found = await this.#find(number, mark)
      const { verdict, row } = found
      if (!isWhole(verdict))
        throw new StoreError(verdict)
      const changes = await change(structuredClone(row))
      if (changes)
        return await this.#write(number, found, changes, row, changes.before ?? null)
      if (!row)
        throw new StoreError('NoVault')
      return await this.#finish(row, found.files, verdict === 'copyBehind')
    }, limit)
  }

  async settle<T extends Take>(seen: Choice, mark: () => Promise<Mark | null>, take: T, change: (taken: Taken<T>, other: Row | null) => Promise<Changes>): Promise<SaveResult> {
    const { number } = seen
    return await locked(lockOf(number), async () => {
      const found = await this.#find(number, mark)
      const { verdict, row, copy } = found
      const now = choiceOf(number, verdict, found)
      if (now.row !== seen.row || now.copy !== seen.copy || verdict !== seen.verdict || isWhole(verdict) || (take === 'backup' && verdict !== 'missing'))
        throw new StoreError('Changed')
      // A lagging file can still have the password from before a change.
      const offered = row && copy && !isAhead(copy.save, row.save)
        ? null
        : copy
      const [taken, other] = take === 'row'
        ? [row, offered]
        : [offered, row]
      if (!taken && take !== 'backup')
        throw new StoreError(verdict)
      const changes = await change(structuredClone(taken) as Taken<T>, structuredClone(other))
      return await this.#write(number, found, { ...changes, bothCopies: true }, take === 'backup'
        ? taken
        : other, 'damage')
    })
  }

  async copies(number: number): Promise<EarlierCopy[]> {
    return await readCopies(this.db, number)
  }

  async drafts(number: number): Promise<Draft[]> {
    return await readDrafts(this.db, number)
  }

  async putDraft(number: number, erasure: string | undefined, draft: Draft): Promise<void> {
    await write(this.db, ['vaults', 'drafts'], draft.sealed.length, async (transaction) => {
      const row = await readPresent(transaction, number)
      if (!row)
        throw new StoreError('NoVault')
      if (row.erasure !== erasure)
        throw new StoreError('Changed')
      transaction.objectStore('drafts').put(draft, [number, draft.id])
    })
  }

  async dropDraft(number: number, id: string): Promise<void> {
    await write(this.db, ['drafts'], 0, transaction => transaction.objectStore('drafts').delete([number, id]))
  }

  async erase(number: number): Promise<void> {
    await locked(lockOf(number), async () => {
      await this.step?.('under the lock')
      // The files first: a copy without its row would be offered to the user again.
      await eraseFiles(number, this.step)
      await this.#transact(0, (transaction) => {
        transaction.objectStore('vaults').delete(number)
        transaction.objectStore('copies').delete(rangeOf(number))
        transaction.objectStore('drafts').delete(rangeOf(number))
      })
    })
  }

  async #find(number: number, mark: () => Promise<Mark | null>): Promise<Found> {
    await this.step?.('under the lock')
    const found = await findIn(this.db, number, mark)
    await this.step?.('after comparing')
    return found
  }

  /** `replaced` becomes an earlier copy, with the reason in `before`. */
  async #write(number: number, found: Found, changes: Changes, replaced: Row | null, before: EarlierCopy['before']): Promise<SaveResult> {
    const { row: changed, drafts, bothCopies } = changes
    if (changed.number !== number)
      throw new TypeError('The row of another vault')
    const now = Date.now()
    const count = found.count + 1
    const sameFile = [found.row, found.copy].find(state => state && isSame(state.file, changed.file))
    const row: Row = {
      ...changed,
      save: {
        count,
        id: crypto.getRandomValues(new Uint8Array(16)).toHex(),
      },
      savedAt: sameFile?.savedAt ?? now,
      bothFrom: bothCopies
        ? count
        : found.row?.bothFrom ?? 0,
    }
    const packed = await pack(row)

    // The earlier copies, with a new file for some of them
    const old = await readCopyInfos(this.db, number)
    const copies = new Map<string, { info: CopyInfo, file?: Bytes }>(old.map(info => [
      info.id,
      { info },
    ]))
    for (const { id, file } of changes.copies ?? []) {
      const copy = copies.get(id)
      if (copy && file)
        copy.file = file
      else
        copies.delete(id)
    }
    if (replaced && changes.replaced !== null && !isSame(replaced.file, row.file)) {
      const { savedAt } = replaced
      const id = copyId(replaced)
      // Not by the clock alone: a wrong one must not make this the oldest.
      const keptAt = before === 'damage'
        ? Math.max(now, ...old.filter(({ before }) => before === 'damage').map(({ keptAt }) => keptAt + 1))
        : now
      copies.delete(id)
      copies.set(id, {
        info: { id, savedAt, before, keptAt },
        file: changes.replaced ?? replaced.file,
      })
    }
    const inOrder = [
      ...copies.values(),
    ].map(({ info }) => info).sort((a, b) => a.id < b.id
      ? -1
      : 1)
    const kept = new Set(keep(inOrder, now))
    // The user may go on with it: it can be the only place of the rest.
    inOrder.filter(({ id }) => [changes.source, row.oldAccess?.password, row.oldAccess?.kit].includes(id)).forEach(info => kept.add(info))

    const added = [
      ...copies.values(),
    ].filter(({ file, info }) => file && kept.has(info))
    const size = added.reduce((size, { file }) => size + file!.length, packed.length)
    await this.#transact(size, (transaction) => {
      transaction.objectStore('vaults').put(packed, number)
      const copyStore = transaction.objectStore('copies')
      old.filter(info => !kept.has(info)).forEach(info => copyStore.delete(keyOf(number, info)))
      added.forEach(({ info, file }) => copyStore.put(file, keyOf(number, info)))
      if (drafts?.change)
        return changeDrafts(transaction, number, drafts.change)
      const draftStore = transaction.objectStore('drafts')
      drafts?.drop?.forEach(id => draftStore.delete([number, id]))
      drafts?.put?.forEach(draft => draftStore.put(draft, [number, draft.id]))
    })
    return await this.#finish(row, found.files, true, packed)
  }

  /** The one transaction of a save, or of an `erase`. */
  async #transact(size: number, change: (transaction: IDBTransaction) => void | Promise<void>): Promise<void> {
    await this.step?.('before the transaction')
    await write(this.db, ['vaults', 'copies', 'drafts'], size, async (transaction) => {
      await change(transaction)
      await this.step?.('in the transaction')
    })
    await this.step?.('after the transaction')
  }

  /** After the transaction: a failure here does not mean that the vault was not saved. */
  async #finish(row: Row, files: CopyFile[], isBehind: boolean, packed?: Bytes): Promise<SaveResult> {
    const secondCopy = isBehind || hasOldState(files, row)
      ? await writeSecond(files, row, packed ?? await pack(row), this.step)
      : 'written'
    return {
      mark: markOf(row),
      secondCopy,
      oldCopyLeft: hasOldState(files, row) || (row.bothFrom > 0 && this.left),
    }
  }
}

/**
 * Opens the database, or throws. It makes an empty one if there is none: then the vaults are `missing`. With a
 * `keeper`, it first tries to delete the other databases.
 */
export async function openStore(place: Place, keeper?: Keeper, step?: Step): Promise<Store> {
  const left = keeper
    ? await removeOld(place, keeper)
    : false
  return new DatabaseStore(await openDatabase(place), left, step)
}

/** Gives whether another database is still there. Only under the lock is it certain which one is in use. */
async function removeOld(place: Place, keeper: Keeper): Promise<boolean> {
  try {
    return await locked('place', async () => {
      if (!isSamePlace((await keeper.state()).place, place) || await removeOthers(place))
        return true
      await keeper.end()
      return false
    })
  }
  catch {
    return true
  }
}

async function opens(place: Place): Promise<boolean> {
  try {
    (await openDatabase(place)).close()
    return true
  }
  catch (error) {
    if (error instanceof StoreError && error.code === 'CannotOpen')
      return false
    throw error
  }
}

function lockedAll<T>([first, ...rest]: number[], run: () => Promise<T>): Promise<T> {
  return first === undefined
    ? run()
    : locked(lockOf(first), () => lockedAll(rest, run))
}

/**
 * Makes a new database from the second copies, after the user has read what goes with the old one: that is `told`.
 * Throws `Changed` if there is more. Whatever ends this before `keeper.use`, the vaults are still where they were.
 */
export async function replaceDatabase(keeper: Keeper, told: Loss[], step?: Step): Promise<void> {
  await locked('place', async () => {
    const { place, stopped } = await keeper.state()
    // It can open after all, and another page may have been faster.
    if (await opens(place))
      return await keeper.use(place)
    if (stopped !== 'replace')
      throw new StoreError('CannotOpen')
    await locked('vaults', async () => {
      const { marked, forgotten } = await keeper.numbers()
      const all = [
        ...new Set([
          ...marked,
          ...await numbersOfFiles(),
        ]),
      ].filter(number => !forgotten.includes(number)).sort((a, b) => a - b)
      await lockedAll(all, async () => {
        const rows: [number, Bytes][] = []
        for (const number of all) {
          const known = await keeper.mark(number)
          const row = newestOf(await readFiles(number))?.row ?? null
          if (!lossOf(row, known).every(type => told.some(loss => loss.type === type && loss.number === number)))
            throw new StoreError('Changed')
          if (row)
            rows.push([number, await pack(row)])
        }
        await keeper.begin()
        await keeper.use(await fillAnother(place, rows, step))
        await step?.('after the new place is saved')
      })
    })
  }, PLACE_LIMIT)
}

/** Gives the first other place that takes these rows. */
async function fillAnother(place: Place, rows: [number, Bytes][], step?: Step): Promise<Place> {
  const size = rows.reduce((size, [, { length }]) => size + length, 0)
  for (const next of otherPlaces(place)) {
    let db: IDBDatabase | undefined
    try {
      db = await openDatabase(next)
      await write(db, ['vaults', 'copies', 'drafts'], size, (transaction) => {
        // An earlier try, or a database that Chrome could not delete, may have left something in it.
        for (const name of transaction.objectStoreNames)
          transaction.objectStore(name).clear()
        rows.forEach(([number, packed]) => transaction.objectStore('vaults').put(packed, number))
      })
      await step?.('before the new place is saved')
      return next
    }
    catch (error) {
      if (!(error instanceof StoreError && ['CannotOpen', 'Closed', 'NotSaved'].includes(error.code)))
        throw error
    }
    finally {
      db?.close()
    }
  }
  throw new StoreError('CannotOpen')
}
