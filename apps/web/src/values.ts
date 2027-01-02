import type { Values } from '@local/app/platform'
import { checkSpace } from '@local/app/store/database'

// `platform.local`: a database of its own, so that a damaged one of the vaults is still noticed. Nothing here is a secret that can be read.

const NAME = 'y3p-values'

let opening: Promise<IDBDatabase> | undefined
function forget(): void {
  opening = undefined
}

function open(): Promise<IDBDatabase> {
  return opening ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open(NAME, 1)
    request.onupgradeneeded = () => request.result.createObjectStore('values')
    request.onerror = () => reject(request.error)
    request.onsuccess = () => {
      const db = request.result
      db.onclose = forget
      db.onversionchange = () => {
        db.close()
        forget()
      }
      resolve(db)
    }
  })
}

/** One transaction: all of it is on the disk when this resolves, or nothing. */
async function once<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => () => T): Promise<T> {
  const db = await open()
  return await new Promise((resolve, reject) => {
    const transaction = db.transaction('values', mode, { durability: 'strict' })
    const result = run(transaction.objectStore('values'))
    transaction.oncomplete = () => resolve(result())
    transaction.onabort = () => reject(transaction.error)
  })
}

/** Once more with a new connection: Safari loses that of a page that slept. */
async function transact<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => () => T): Promise<T> {
  // As for the vaults: a full disk can damage a database.
  if (mode === 'readwrite')
    await checkSpace()
  try {
    return await once(mode, run)
  }
  catch {
    opening?.then(db => db.close(), () => {})
    forget()
    return await once(mode, run)
  }
}

type Changes = Parameters<Parameters<Values['watch']>[0]>[0]

const channel = new BroadcastChannel(NAME)
const listeners = new Set<(changes: Changes) => void>()
const hear = (changes: Changes): void => listeners.forEach(changed => changed(changes))
channel.onmessage = ({ data }: MessageEvent<Changes>) => hear(data)

function tell(changes: Changes): void {
  channel.postMessage(changes)
  hear(structuredClone(changes))
}

export const local: Values = {
  get: names => transact('readonly', (store) => {
    const keys = store.getAllKeys()
    const values = store.getAll()
    const wanted = names === null
      ? null
      : [names].flat()
    return () => Object.fromEntries(keys.result
      .map((key, index) => [key as string, values.result[index]] as const)
      .filter(([key]) => !wanted || wanted.includes(key))) as any
  }),
  async set(values) {
    await transact('readwrite', (store) => {
      for (const [name, value] of Object.entries(values))
        store.put(value, name)
      return () => {}
    })
    tell(Object.fromEntries(Object.entries(values).map(([name, newValue]) => [
      name,
      { newValue },
    ])))
  },
  async remove(names) {
    const all = [names].flat()
    await transact('readwrite', (store) => {
      all.forEach(name => store.delete(name))
      return () => {}
    })
    tell(Object.fromEntries(all.map(name => [name, {}])))
  },
  watch(changed) {
    listeners.add(changed)
    return () => void listeners.delete(changed)
  },
}
