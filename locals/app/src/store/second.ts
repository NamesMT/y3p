import type { StorageType } from '@local/ui'
import type { Bytes, Saved, SealedForPasskey } from '@y3p/core'
import type { Passkey } from '../passkey'

// The second copy of a vault: two files in the private file storage of the extension, which survived every
// damage to the database. They are written in turns, so that a write that is cut off never touches the
// newest whole one.

/** Everything of one vault that is saved together. */
export interface Row extends Saved {
  /** This device's own number for the vault. */
  number: number
  vaultId: Bytes
  deviceId: Bytes
  secretKey: Bytes
  /** Our own count, and 16 random bytes in hex that are new for every write. */
  save: { count: number, id: string }
  /** When this `file` was saved. A later save that changes only something else leaves it. */
  savedAt: number
  removedAt: number | null
  /** How often the password was set. */
  passwordSet: number
  /** Random at each password change. Independent changes can have the same count. */
  passwordId: string
  /** The `count` of the last save after which no older second copy may stay. */
  bothFrom: number
  /** Random, and new whenever something was erased for good. Nobody may save what they read before that. */
  erasure?: string
  exported: { at: number, kitId: string | null, passwordSet: number, entries: number, mark: Bytes | null } | null
  /** Also before confirmation, for comparing two locked states after damage. */
  kitId: string | null
  /** The id of the kit that the user confirmed. */
  kitSaved: string | null
  /** Where else the vault is kept, and what this device knows of that place. */
  sync?: SyncState
  /**
   * Another device set a new password or kit. This earlier copy opens with the old one, and stays until the user
   * has shown that they know the new one, or has set another. Each can have its own: see `keys/access.ts`.
   */
  oldAccess?: { password?: string, kit?: string }
  /** Its secrets open the vault and the entries with the extra lock, as long as the password is this one: see `keys/passkey.ts`. */
  passkey?: Passkey & { sealed: SealedForPasskey, passwordId: string }
  /**
   * Entries that another device gave the extra lock, in hex: earlier copies or drafts here can still have their secrets
   * without it, until their key is there. See `sealLeft` in `keys/lock.ts`.
   */
  unsealed?: string[]
  /** Of a vault with new keys: what `keys/fresh.ts` still has to say about it. Only this device has that. */
  fresh?: Fresh
}

/** A vault was made from another one here, with new keys. */
export interface Fresh {
  /** The number of the old vault */
  from: number
  /** Where the old one was synced when somebody last looked: nobody knows that while it is locked. */
  storage: StorageType | null
  /** What the old one had then: a sealed mark, which only the old vault opens. */
  mark: Bytes
  /** The copied entries outside of the trash, whose secrets have to be changed on their websites */
  ids: string[]
  /** Those of `ids` for which that was done */
  done: string[]
  /** How many entries were not copied, because only a later version understands them */
  refused: number
  /** So was something outside of the entries. */
  hasUnknown: boolean
}

/** Nothing in it is secret but `place`, which is sealed for this device. */
export interface SyncState {
  /** Random, and new whenever the place, the login or the id of this device changes. */
  id: string
  type: StorageType
  /** For the user, and for the permission of Chrome. */
  address: string
  place: Bytes
  /** By device: the tag of the file that was merged last, and when it was read. */
  known: Record<string, { tag: string, at: number }>
  /** Of the try to connect that is not done yet. Only that one may take the place away again. */
  attempt?: string
  /** The user wants everything on the server deleted, and all of it is here. The answer to that can get lost. */
  isDeleting?: true
  /** The last upload that began. */
  sent?: SentFile
  /** An upload that this device has read back, so that the kit opens it if this computer is gone. */
  copy?: SentFile & { at: number, /** Like that of `exported` */ mark: Bytes }
  /** Where the vault was before it moved here. */
  old?: OldPlace
  /** The other devices of the vault that have saved nothing here since it moved. */
  waiting?: string[]
  /** The place to which it moves, until that has let this device in. */
  next?: Pick<SyncState, 'address' | 'place'>
  /** By how many milliseconds the clock of the storage is ahead of this one. Only if that is more than a day. */
  ahead?: number
}

/** Only read from now on, apart from the notice that the vault has moved. */
interface OldPlace extends Pick<SyncState, 'type' | 'address' | 'place' | 'known'> {
  /** When to read it once more, and leave the notice. `null`: it is there, or nobody can leave it any more. */
  noticeDue: number | null
  /** The removed devices whose access there is over. Only on our server. */
  ended?: string[]
  /** When to try that again. */
  endDue?: number
  /** Whom a removed device let in there. Nobody reads what they saved. */
  strangers?: string[]
  /** Who had access there until this device ended it for all. What they saved is still read. */
  readers?: string[]
}

interface SentFile {
  /** Its fingerprint in hex */
  file: string
  kitId: string | null
  passwordSet: number
}

/** Of the earlier copy that a state becomes. It sorts by the order of the saves. */
export function copyId({ save }: Row): string {
  return `${String(save.count).padStart(10, '0')}-${save.id}`
}

/** Only for tests: called at each step, so that they can stop there. No other build has these calls. */
export type Step = (name: string) => Promise<void>

export type SecondCopy = 'written' | 'failed'

declare global {
  // Only the types for workers have it.
  interface FileSystemFileHandle {
    createSyncAccessHandle: () => Promise<{
      truncate: (size: number) => void
      write: (bytes: Bytes, options: { at: number }) => number
      flush: () => void
      close: () => void
    }>
  }
}

// A packed row: the SHA-256 of the rest, the length of the JSON, the JSON of everything but the file, the
// file. The database has the same bytes: Chrome can also give damaged ones from there without an error.
const HASH = 32
const HEAD = HASH + 4

/** JSON has no bytes and no `bigint`. They become lists with the name of the type, and so do lists. */
function toJson(value: unknown): unknown {
  if (value === null || typeof value === 'string' || typeof value === 'boolean' || Number.isFinite(value))
    return value
  if (typeof value === 'bigint') {
    return [
      'n',
      String(value),
    ]
  }
  if (value instanceof Uint8Array) {
    return [
      'b',
      value.toBase64(),
    ]
  }
  if (Array.isArray(value)) {
    return [
      'a',
      ...value.map(toJson),
    ]
  }
  if (typeof value === 'object' && [Object.prototype, null].includes(Object.getPrototypeOf(value))) {
    return Object.fromEntries(Object.entries(value)
      .filter(([, value]) => value !== undefined)
      .map(([key, value]) => [
        key,
        toJson(value),
      ]))
  }
  throw new TypeError('Not a value that can be saved')
}

function fromJson(value: unknown): unknown {
  if (value === null || typeof value !== 'object')
    return value
  if (!Array.isArray(value)) {
    return Object.fromEntries(Object.entries(value).map(([key, value]) => [
      key,
      fromJson(value),
    ]))
  }
  const [type, ...rest] = value
  if (type === 'n')
    return BigInt(rest[0])
  return type === 'b'
    ? Uint8Array.fromBase64(rest[0])
    : rest.map(fromJson)
}

async function hash(packed: Bytes): Promise<Bytes> {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', packed.subarray(HASH)))
}

export async function pack({ file, ...rest }: Row): Promise<Bytes> {
  // Bytes that were given away to another worker look like this.
  if (!file.length)
    throw new TypeError('An empty file is not a vault')
  const json = new TextEncoder().encode(JSON.stringify(toJson(rest)))
  const packed = new Uint8Array(HEAD + json.length + file.length)
  new DataView(packed.buffer).setUint32(HASH, json.length)
  packed.set(json, HEAD)
  packed.set(file, HEAD + json.length)
  packed.set(await hash(packed))
  return packed
}

/** What `pack` made. `null` if anything in it has changed. */
export async function unpack(packed: Bytes): Promise<Row | null> {
  if (packed.length < HEAD)
    return null
  const found = await hash(packed)
  return found.every((byte, i) => byte === packed[i])
    ? parse(packed)
    : null
}

/** Without a look at the checksum, for where nothing can be waited for. */
export function parse(packed: Bytes): Row | null {
  try {
    const end = HEAD + new DataView(packed.buffer, packed.byteOffset).getUint32(HASH)
    const rest = fromJson(JSON.parse(new TextDecoder().decode(packed.subarray(HEAD, end)))) as Omit<Row, 'file'>
    const isRow = Number.isInteger(rest.number) && Number.isInteger(rest.save.count) && end < packed.length
    return isRow
      ? {
          ...rest,
          file: packed.slice(end),
        }
      : null
  }
  catch {
    return null
  }
}

/** One of the two files. `row` is `null` if it is not whole. */
export interface CopyFile {
  name: string
  exists: boolean
  row: Row | null
}

const NAME = /^vault-(\d+)\.[ab]$/
const namesOf = (number: number): string[] => [`vault-${number}.a`, `vault-${number}.b`]

const isError = (error: unknown, name: string): boolean => error instanceof DOMException && error.name === name

const pause = (ms: number) => new Promise(resolve => setTimeout(resolve, ms))

/** Tries again for a second. A page that was just closed can keep a file for a moment. */
async function patiently<T>(run: () => Promise<T>, isPassing: (error: unknown) => boolean): Promise<T> {
  const end = Date.now() + 1000
  while (true) {
    try {
      return await run()
    }
    catch (error) {
      if (!isPassing(error) || Date.now() > end)
        throw error
      await pause(20)
    }
  }
}

const isInUse = (error: unknown): boolean => isError(error, 'NoModificationAllowedError')

async function readFile(number: number, name: string): Promise<CopyFile> {
  let exists = false
  try {
    const packed = await patiently(async () => {
      const folder = await navigator.storage.getDirectory()
      const handle = await folder.getFileHandle(name)
      exists = true
      const file = await handle.getFile()
      return new Uint8Array(await file.arrayBuffer())
    // Without the lock, another page can write it at this moment.
    }, error => !isError(error, 'NotFoundError'))
    const row = await unpack(packed)
    return {
      name,
      exists,
      row: row?.number === number
        ? row
        : null,
    }
  }
  catch {
    return { name, exists, row: null }
  }
}

export async function readFiles(number: number): Promise<CopyFile[]> {
  return await Promise.all(namesOf(number).map(name => readFile(number, name)))
}

/** The file with the newest whole copy. */
export function newestOf(files: CopyFile[]): CopyFile | undefined {
  return files
    .filter(({ row }) => row)
    .sort((a, b) => b.row!.save.count - a.row!.save.count)[0]
}

/** Whether a file has, or could have, a state from before `bothFrom`. */
export function hasOldState(files: CopyFile[], { bothFrom }: Row): boolean {
  return bothFrom > 0 && files.some(({ exists, row }) => exists && !(row && row.save.count >= bothFrom))
}

async function writeFile(name: string, packed: Bytes, step?: Step): Promise<void> {
  const folder = await navigator.storage.getDirectory()
  const file = await folder.getFileHandle(name, { create: true })
  const handle = await patiently(() => file.createSyncAccessHandle(), isInUse)
  try {
    handle.truncate(0)
    const half = packed.length >> 1
    let written = handle.write(packed.subarray(0, half), { at: 0 })
    await step?.('half of a file')
    written += handle.write(packed.subarray(half), { at: half })
    if (written !== packed.length)
      throw new Error('The disk took only a part')
    handle.flush()
  }
  finally {
    handle.close()
  }
}

/**
 * Brings the files up to date: one of them gets what is saved now, and so does each with a state from before
 * `bothFrom`. The newest whole one is touched last, and only once the other has what is saved now.
 */
export async function writeSecond(files: CopyFile[], row: Row, packed: Bytes, step?: Step): Promise<SecondCopy> {
  const isCurrent = (file: CopyFile): boolean => file.row?.save.id === row.save.id
  const newest = newestOf(files)
  const inOrder = files.toSorted((a, b) => Number(a === newest) - Number(b === newest))
  for (const file of inOrder) {
    if (files.some(isCurrent) && !hasOldState([file], row))
      continue
    if (file === newest && !files.some(isCurrent))
      break
    try {
      await writeFile(file.name, packed, step)
      file.row = row
    }
    catch {
      // What was in it is cut off, or still there.
      file.row = null
    }
    file.exists = true
    await step?.('a file written')
  }
  return files.some(isCurrent)
    ? 'written'
    : 'failed'
}

export async function eraseFiles(number: number, step?: Step): Promise<void> {
  const folder = await navigator.storage.getDirectory()
  for (const name of namesOf(number)) {
    try {
      await patiently(() => folder.removeEntry(name), isInUse)
    }
    catch (error) {
      if (!isError(error, 'NotFoundError'))
        throw error
    }
    await step?.('a file erased')
  }
}

/** The numbers of all vaults that have a file, also of those whose files are not whole. */
export async function numbersOfFiles(): Promise<number[]> {
  const numbers = new Set<number>()
  try {
    const folder = await navigator.storage.getDirectory()
    for await (const name of folder.keys()) {
      const number = NAME.exec(name)?.[1]
      if (number)
        numbers.add(Number(number))
    }
  }
  catch {
    // Without the private file storage, the database still has its vaults, and the marks tell what is missing.
  }
  return [...numbers]
}

// For a page that got `DiskFull` or `NoDatabase` from the store, and for nothing else. What these two give is only
// shown, so that the user still gets at the codes: it is never saved, exported or merged. It can lack the last
// save: then the mark has a greater count. In a browser that started on a full disk, Chrome sometimes cannot
// read any of the files, which looks here as if there were none.

/** The newest whole second copy, without opening the database or writing anything. */
export async function readSecondCopy(number: number): Promise<Row | null> {
  return newestOf(await readFiles(number))?.row ?? null
}

/** The numbers that have one. */
export async function secondCopyNumbers(): Promise<number[]> {
  const rows = await Promise.all((await numbersOfFiles()).map(readSecondCopy))
  return rows.flatMap(row => row
    ? [row.number]
    : []).sort((a, b) => a - b)
}
