import type { Bytes } from '@y3p/core'
import type { CopyInfo, EarlierCopy } from './copies'
import type { Row } from './second'
import { StoreError } from './error'
import { parse, unpack } from './second'

/** Where the database is: in the default storage, or in a storage bucket, which Chrome can lose more easily. */
export type Place = { type: 'default', name: string } | { type: 'bucket', name: string }

/** An unsaved form. */
export interface Draft {
  id: string
  /** The device id that it is sealed for. */
  device: Bytes
  savedAt: number
  sealed: Bytes
}

/**
 * In the order in which `replaceDatabase` tries them. The first one is where every device starts. The bucket is for the
 * older kind of database, where a damaged one blocks every other name in the default storage.
 */
export const PLACES: Place[] = [
  { type: 'default', name: 'y3p' },
  { type: 'default', name: 'y3p-2' },
  // For an extension of Chrome. In a website, all storage is deleted together, so a bucket would help nobody.
  ...globalThis.location?.protocol === 'chrome-extension:' && 'storageBuckets' in navigator
    ? [
        { type: 'bucket' as const, name: 'y3p' },
      ]
    : [],
]

export const isSamePlace = (a: Place, b: Place): boolean => a.type === b.type && a.name === b.name
export const otherPlaces = (place: Place): Place[] => PLACES.filter(other => !isSamePlace(other, place))

declare global {
  interface Navigator {
    storageBuckets: {
      open: (name: string, options: { persisted: boolean, durability: 'strict' }) => Promise<{ indexedDB: IDBFactory }>
      delete: (name: string) => Promise<void>
      keys: () => Promise<string[]>
    }
  }
}

/** In milliseconds. Chrome gave no answer: that is not a damaged database. */
const LIMIT = 10_000

function inTime<T>(run: Promise<T>): Promise<T> {
  const { promise, reject } = Promise.withResolvers<never>()
  const timer = setTimeout(() => reject(new StoreError('Busy')), LIMIT)
  return Promise.race([
    run,
    promise,
  ]).finally(() => clearTimeout(timer))
}

function answer<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}

// `vaults`: the packed row, by number.
// `copies`: the file, by [number, id, savedAt, before, keptAt], so that choosing which ones stay reads no file.
// `drafts`: by [number, id].
const STORES = ['vaults', 'copies', 'drafts'] as const
type StoreName = typeof STORES[number]

/** The error of Chrome for a database that it cannot open, now and after every restart. */
const DAMAGED = 'UnknownError'
/**
 * On a full disk, Chrome 157 can take a whole database of the older kind for a damaged one. Then a failed
 * write **deletes everything in it**, and opening it can fail. That happened only with no space at all, so
 * with less than this it is neither opened nor written, and no failure counts as damage.
 */
const ENOUGH = 1024 ** 2

export async function checkSpace(size = 0, cause?: Error): Promise<void> {
  const { usage = 0, quota = Infinity } = await navigator.storage.estimate().catch((): StorageEstimate => ({}))
  if (quota - usage < size + ENOUGH || cause?.name === 'QuotaExceededError')
    throw new StoreError('DiskFull', { cause })
}

async function openOnce({ type, name }: Place): Promise<IDBDatabase> {
  const factory = type === 'default'
    ? indexedDB
    : (await navigator.storageBuckets.open(name, { persisted: true, durability: 'strict' })).indexedDB
  const request = factory.open(name, 1)
  request.onupgradeneeded = () => STORES.forEach(store => request.result.createObjectStore(store))
  const db = await answer(request)
  // Another page deletes it: see `removeOthers`.
  db.onversionchange = () => db.close()
  if (STORES.some(store => !db.objectStoreNames.contains(store))) {
    db.close()
    throw new DOMException('A database without its parts', DAMAGED)
  }
  return db
}

/** A database that is open, or being opened, holds this lock, shared with others. */
const LOCK = 'database'

function openHeld(place: Place): Promise<IDBDatabase> {
  const { promise, resolve, reject } = Promise.withResolvers<IDBDatabase>()
  navigator.locks.request(LOCK, { mode: 'shared' }, async () => {
    const db = await openOnce(place)
    const { promise: closed, resolve: release } = Promise.withResolvers<void>()
    const close = db.close.bind(db)
    db.close = () => {
      close()
      release()
    }
    db.onclose = () => release()
    resolve(db)
    await closed
  }).catch(reject)
  return promise
}

/** Tries three times within 2 seconds. Only a damaged database gives `CannotOpen`, because that can replace it. */
export async function openDatabase(place: Place): Promise<IDBDatabase> {
  for (let tries = 1; ; tries++) {
    await checkSpace()
    const opening = openHeld(place)
    try {
      return await inTime(opening)
    }
    catch (cause) {
      if (cause instanceof StoreError) {
        opening.then(db => db.close(), () => {})
        throw cause
      }
      const error = cause as Error
      await checkSpace(0, error)
      if (error.name === 'VersionError')
        throw new StoreError('NewerDatabase', { cause })
      if (tries === 3) {
        throw new StoreError(error.name === DAMAGED
          ? 'CannotOpen'
          : 'Busy', { cause })
      }
      await new Promise(resolve => setTimeout(resolve, tries * 500))
    }
  }
}

function start(db: IDBDatabase, stores: StoreName[], mode: IDBTransactionMode): IDBTransaction {
  try {
    return db.transaction(stores, mode, { durability: 'strict' })
  }
  catch (cause) {
    throw new StoreError('Closed', { cause })
  }
}

/**
 * One transaction, which is on the disk when this resolves. If it fails, nothing of it was saved. `change`
 * makes its requests at once, or right after the answer to another one. `size` is about how many bytes it adds.
 */
export async function write(db: IDBDatabase, stores: StoreName[], size: number, change: (transaction: IDBTransaction) => unknown): Promise<void> {
  await checkSpace(size)
  const transaction = start(db, stores, 'readwrite')
  let refused: unknown
  const saved = new Promise<void>((resolve, reject) => {
    transaction.oncomplete = () => resolve()
    transaction.onabort = () => reject(new StoreError('NotSaved', { cause: transaction.error ?? refused }))
  })
  const changed = (async () => change(transaction))().catch((error) => {
    refused = error
    try {
      transaction.abort()
    }
    catch {
      // It was aborted already, and `saved` has the reason.
    }
    // The reason why `change` gave up says more than that the transaction was aborted.
    if (!(error instanceof DOMException))
      throw error
  })
  await Promise.all([
    changed,
    saved,
  ])
}

async function read<T>(db: IDBDatabase, store: StoreName, run: (store: IDBObjectStore) => Promise<T>): Promise<T> {
  try {
    return await run(start(db, [store], 'readonly').objectStore(store))
  }
  catch (cause) {
    throw cause instanceof StoreError
      ? cause
      : new StoreError('Closed', { cause })
  }
}

/** Everything that belongs to one vault in `copies` and `drafts`. */
export const rangeOf = (number: number): IDBKeyRange => IDBKeyRange.bound([number], [number, []])

/** `damaged`: there is something, but it cannot be read, or it is not what was written. */
export async function readRow(db: IDBDatabase, number: number): Promise<{ row: Row | null, damaged: boolean }> {
  for (let tries = 1; ; tries++) {
    try {
      const packed: Bytes | undefined = await read(db, 'vaults', store => answer(store.get(number)))
      const row = packed
        ? await unpack(packed)
        : null
      return { row, damaged: Boolean(packed) && !row }
    }
    catch (error) {
      // A file of the database is missing. Chrome says so, and gives the same answer for ever.
      const { cause } = error as StoreError
      if (!(cause instanceof DOMException && cause.name === 'NotReadableError'))
        throw error
      if (tries === 3)
        return { row: null, damaged: true }
      await new Promise(resolve => setTimeout(resolve, 50))
    }
  }
}

/** What is saved, read in the same transaction. `null` if the vault is not there, or removed. */
export async function readPresent(transaction: IDBTransaction, number: number): Promise<Row | null> {
  const packed: Bytes | undefined = await answer(transaction.objectStore('vaults').get(number))
  const row = packed && parse(packed)
  return row && row.removedAt === null
    ? row
    : null
}

export async function readNumbers(db: IDBDatabase): Promise<number[]> {
  return await read(db, 'vaults', store => answer(store.getAllKeys())) as number[]
}

type CopyKey = [number: number, id: string, savedAt: number, before: string, keptAt: number]

export function keyOf(number: number, { id, savedAt, before, keptAt }: CopyInfo): CopyKey {
  return [
    number,
    id,
    savedAt,
    before ?? '',
    keptAt,
  ]
}

function infoOf([, id, savedAt, before, keptAt]: CopyKey): CopyInfo {
  return {
    id,
    savedAt,
    before: before as EarlierCopy['before'] || null,
    keptAt,
  }
}

/** In the order of the saves. */
export async function readCopyInfos(db: IDBDatabase, number: number): Promise<CopyInfo[]> {
  const keys = await read(db, 'copies', store => answer(store.getAllKeys(rangeOf(number))))
  return (keys as CopyKey[]).map(infoOf)
}

/** One by one, so that one that cannot be read hides no other. */
export async function readCopies(db: IDBDatabase, number: number): Promise<(EarlierCopy & CopyInfo)[]> {
  return await read(db, 'copies', async (store) => {
    const keys = await answer(store.getAllKeys(rangeOf(number))) as CopyKey[]
    return await Promise.all(keys.map(async (key) => {
      const info = infoOf(key)
      for (let tries = 1; ; tries++) {
        const request: IDBRequest<Bytes | undefined> = store.get(key)
        // Otherwise one missing file ends the transaction and hides the others.
        request.addEventListener('error', event => event.preventDefault())
        try {
          const file = await answer(request)
          return { ...info, file: file ?? null }
        }
        catch (error) {
          // As in readRow. A null file will be deleted on the next key change.
          if (!(error instanceof DOMException && error.name === 'NotReadableError'))
            throw error
          if (tries === 3)
            return { ...info, file: null }
        }
      }
    }))
  })
}

/** Read and replace together, so that a form cannot be overwritten by an older draft during recovery. */
export async function changeDrafts(transaction: IDBTransaction, number: number, change: (draft: Draft) => Draft | null): Promise<void> {
  const store = transaction.objectStore('drafts')
  const drafts: Draft[] = await answer(store.getAll(rangeOf(number)))
  for (const draft of drafts) {
    const changed = change(draft)
    if (changed)
      store.put(changed, [number, draft.id])
    else
      store.delete([number, draft.id])
  }
}

export async function readDrafts(db: IDBDatabase, number: number): Promise<Draft[]> {
  return await read(db, 'drafts', store => answer(store.getAll(rangeOf(number))))
}

async function remove({ type, name }: Place): Promise<void> {
  if (type === 'bucket')
    return await navigator.storageBuckets.delete(name)
  const request = indexedDB.deleteDatabase(name)
  const { promise, reject } = Promise.withResolvers<never>()
  // A frozen page has it open.
  request.onblocked = () => reject(new Error('In use'))
  await Promise.race([
    answer(request),
    promise,
  ])
}

/**
 * Tries to delete every database but this one. Gives whether one is still there. Only while nobody has any database
 * open: when Chrome fails to delete a damaged one of the newer kind, whoever opens or writes another one at that moment
 * can wait for ever.
 */
export async function removeOthers(place: Place): Promise<boolean> {
  return await navigator.locks.request(LOCK, { ifAvailable: true }, async (lock) => {
    if (!lock)
      return true
    const results = await Promise.allSettled(otherPlaces(place).map(other => inTime(remove(other))))
    return results.some(({ status }) => status === 'rejected')
  })
}
