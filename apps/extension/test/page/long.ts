import type { Place } from '@local/app/store/database'
import type { Row } from '@local/app/store/second'
import type { Bytes, Core, Credential, Vault } from '@y3p/core'
import { keyOf, openDatabase, readCopies, readCopyInfos, readDrafts, readNumbers, readRow, write } from '@local/app/store/database'
import { numbersOfFiles, readFiles } from '@local/app/store/second'
import { loadCore, toUtf8 } from '@y3p/core'

// For the long random run: everything that is on this device, read behind the back of the app. It opens and closes
// the database itself, without locks, so it must be called only while nothing is being saved.

const clock = { storageMs: null, jumpedMs: 0n }

/** An entry with all of its values, the newest first. */
export interface SeenEntry {
  id: string
  kind: 'code' | 'password' | 'token'
  name: string
  account: string
  inTrash: boolean
  secrets: string[]
  notes: string[]
}

/** One encrypted file of a vault, wherever it is. `entries` is `null` if the key does not open it. */
export interface SeenFile {
  hash: string
  name: string | null
  entries: SeenEntry[] | null
}
export interface SeenRow extends SeenFile {
  save: { count: number, id: string }
  removed: boolean
}

export interface SeenVault {
  number: number
  row: SeenRow | null
  /** The two files of the second copy. `null` for one that is not whole, or not there. */
  second: (SeenRow | null)[]
  copies: (SeenFile & { id: string, savedAt: number, before: string | null })[]
  /** The text of each, or `null` if it does not open. */
  drafts: (string | null)[]
}

const hex = async (bytes: Bytes) => new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)).toHex()

function contents(vault: Vault): SeenEntry[] {
  const all = (id: Bytes, field: 'otp' | 'password' | 'token' | 'notes') => vault.reveal(id, field)
    .sort((a, b) => Number(b.current) - Number(a.current))
    .map(({ value }) => value)
  return vault.list().map(({ id, kind, name, account, inTrash }) => ({
    id: id.toHex(),
    kind: kind!,
    name,
    account: account ?? '',
    inTrash: inTrash !== null,
    secrets: all(id, kind === 'code'
      ? 'otp'
      : kind!),
    notes: all(id, 'notes'),
  }))
}

function opened(core: Core, file: Bytes, credential: Credential): Vault | null {
  try {
    return core.restoreBackup({
      file,
      credential,
      deviceName: '',
      clock,
    }).vault
  }
  catch (error) {
    if ((error as { code?: string }).code !== 'WrongCredential')
      throw error
    return null
  }
}

async function fileOf(core: Core, file: Bytes, key: string | undefined): Promise<SeenFile> {
  const hash = await hex(file)
  const vault = key
    ? opened(core, file, {
        type: 'sessionKey',
        key: Uint8Array.fromHex(key),
      })
    : null
  if (!vault)
    return { hash, name: null, entries: null }
  try {
    return {
      hash,
      name: vault.name(),
      entries: contents(vault),
    }
  }
  finally {
    vault.lock()
  }
}

async function withDatabase<T>(place: Place, run: (db: IDBDatabase) => Promise<T>): Promise<T> {
  const db = await openDatabase(place)
  try {
    return await run(db)
  }
  finally {
    db.close()
  }
}

type Typed = { password: string } | { kit: string, password?: string }

function credentialOf(typed: Typed, secretKey: Bytes): Credential {
  if (!('kit' in typed)) {
    return {
      type: 'password',
      password: toUtf8(typed.password),
      secretKey,
    }
  }
  return {
    type: 'kit',
    code: toUtf8(typed.kit),
    ...typed.password !== undefined && {
      password: toUtf8(typed.password),
    },
  }
}

export const long = {
  /** The key of a vault on this device, or `null` if this password opens neither state of it. */
  async keyOf(place: Place, number: number, password: string): Promise<string | null> {
    const core = await loadCore()
    const { row } = await withDatabase(place, db => readRow(db, number))
    const rows = [
      row,
      ...(await readFiles(number)).map(({ row }) => row),
    ]
    for (const found of rows) {
      const vault = found && opened(core, found.file, credentialOf({ password }, found.secretKey))
      if (vault) {
        const key = vault.sessionKey().toHex()
        vault.lock()
        return key
      }
    }
    return null
  },

  /** `keys`: of the vaults, by their numbers. */
  async look(place: Place, keys: Record<number, string>): Promise<SeenVault[]> {
    const core = await loadCore()
    return await withDatabase(place, async (db) => {
      // Also where only copies or drafts are left
      const left = await Promise.all((['copies', 'drafts'] as const).map(name => new Promise<number[]>((resolve, reject) => {
        const request = db.transaction(name).objectStore(name).getAllKeys()
        request.onsuccess = () => resolve((request.result as [number][]).map(([number]) => number))
        request.onerror = () => reject(request.error)
      })))
      const numbers = new Set([
        ...await readNumbers(db),
        ...await numbersOfFiles(),
        ...left.flat(),
      ])
      const seen: SeenVault[] = []
      for (const number of [...numbers].sort((a, b) => a - b)) {
        const key = keys[number]
        const seeRow = async (row: Row | null): Promise<SeenRow | null> => row && {
          ...await fileOf(core, row.file, key),
          save: row.save,
          removed: row.removedAt !== null,
        }
        const { row } = await readRow(db, number)
        const second = await readFiles(number)
        const any = row ?? second.find(({ row }) => row)?.row
        const drafts = await readDrafts(db, number)
        const vault = key && any
          ? opened(core, any.file, {
              type: 'sessionKey',
              key: Uint8Array.fromHex(key),
            })
          : null
        seen.push({
          number,
          row: await seeRow(row),
          second: await Promise.all(second.map(({ row }) => seeRow(row))),
          copies: await Promise.all((await readCopies(db, number)).map(async ({ id, savedAt, before, file }) => ({
            ...file
              ? await fileOf(core, file, key)
              : { hash: '', name: null, entries: null },
            id,
            savedAt,
            before,
          }))),
          drafts: drafts.map(({ device, sealed }) => {
            try {
              return new TextDecoder().decode(vault!.openLocal(device, 'draft', sealed))
            }
            catch {
              return null
            }
          }),
        })
        vault?.lock()
      }
      return seen
    })
  },

  /** Which files of a vault open with this. `known`: the hashes of those that need no look. */
  async opening(place: Place, number: number, typed: Typed, known: string[]): Promise<{ opens: string[], tried: string[] }> {
    const core = await loadCore()
    const files = await withDatabase(place, async (db) => {
      const { row } = await readRow(db, number)
      const second = (await readFiles(number)).flatMap(({ row }) => row ?? [])
      const secretKey = (row ?? second[0])?.secretKey
      return secretKey
        ? [
            ...[row, ...second].flatMap(row => row ?? []),
            ...(await readCopies(db, number)).flatMap(({ file }) => file
              ? { file, secretKey }
              : []),
          ]
        : []
    })
    const tried = new Set(known)
    const opens: string[] = []
    for (const { file, secretKey } of files) {
      const hash = await hex(file)
      if (tried.has(hash))
        continue
      tried.add(hash)
      const vault = opened(core, file, credentialOf(typed, secretKey))
      if (vault) {
        vault.lock()
        opens.push(hash)
      }
    }
    return {
      opens,
      tried: [...tried],
    }
  },

  // Damage of one record. That of the whole database is done to its files, while no browser runs.

  async loseRow(place: Place, number: number): Promise<void> {
    await withDatabase(place, db => write(db, ['vaults'], 0, tx => tx.objectStore('vaults').delete(number)))
  },
  /** As Chrome gives a large value that it damaged: no error, but not what was written. */
  async spoilRow(place: Place, number: number): Promise<void> {
    await withDatabase(place, db => write(db, ['vaults'], 0, tx => tx.objectStore('vaults').put(new Uint8Array(500).fill(7), number)))
  },
  async spoilCopy(place: Place, number: number): Promise<string | null> {
    return await withDatabase(place, async (db) => {
      const info = (await readCopyInfos(db, number)).at(-1)
      if (info)
        await write(db, ['copies'], 0, tx => tx.objectStore('copies').put(new Uint8Array(500).fill(7), keyOf(number, info)))
      return info?.id ?? null
    })
  },
}
