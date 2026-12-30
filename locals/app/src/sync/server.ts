import type { Answer, Json } from './http'
import type { Expected, PreparedPut, StorageList, StorageProblem, VaultStorage } from './storage'
import { isObject, jsonOf, send, sendPut, waitOf } from './http'
import { exactly, isDeviceId, isVaultId, readAddress } from './names'
import { MAX_FILE, StorageError } from './storage'

// Our own server: `spec/sync.md`, section 3.

const MOST_JSON = 1024 * 1024
/** The server answers after 25 seconds at the latest. */
const WAITING = 40_000

export interface ServerLogin {
  address: string
  token: string
}

export interface ServerDevice {
  device: string
  addedBy: string | null
  addedMs: number
  seenMs: number
}

interface ServerList extends StorageList {
  cursor: string
  devices: ServerDevice[]
}

export interface ServerStorage extends VaultStorage {
  list: () => Promise<ServerList>
  /** Gives the new cursor as soon as something changed, or after some time the same one. */
  wait: (cursor: string, signal: AbortSignal) => Promise<string>
}

/** A token or code: 32 random bytes in base64url. The device makes them, and saves them before it sends them. */
export function newSecret(): string {
  return crypto.getRandomValues(new Uint8Array(32)).toBase64({ alphabet: 'base64url', omitPadding: true })
}

/** `taken`: something in a request for access is used for something else. `code`: a code that is not valid (any more). */
export class ServerRefusal extends Error {
  override readonly name = 'ServerRefusal'
  constructor(readonly code: 'code' | 'taken') {
    super(code)
  }
}

const problems: Record<string, StorageProblem> = {
  '401 unauthorized': 'refused',
  '404 notFound': 'gone',
  '412 changed': 'conflict',
  '413 tooLarge': 'tooLarge',
  '429 busy': 'busy',
  '503 unavailable': 'busy',
  '507 full': 'full',
}

function problemOf(answer: Answer): Error {
  // A proxy in front of the server answers for it when it is down.
  if ([502, 504].includes(answer.status))
    return new StorageError('offline', waitOf(answer))
  const said = jsonOf(answer)
  if (!said) {
    return new StorageError(answer.status === 429 || answer.status === 503
      ? 'busy'
      : 'notStorage', waitOf(answer))
  }
  const word = said.error
  if ((answer.status === 403 && word === 'code') || (answer.status === 409 && word === 'taken'))
    return new ServerRefusal(word)
  return new StorageError((typeof word === 'string' && problems[`${answer.status} ${word}`]) || 'notStorage', waitOf(answer))
}

interface Asking {
  body?: Json
  waitMs?: number
  signal?: AbortSignal
}

async function ask({ address, token }: { address: string, token?: string }, method: 'GET' | 'POST' | 'DELETE', path: string, { body, ...rest }: Asking = {}): Promise<Json> {
  const answer = await send({
    method,
    url: urlOf(address, path),
    headers: {
      ...(token && { authorization: `Bearer ${token}` }),
      ...(body && { 'content-type': 'application/json' }),
    },
    body: body && JSON.stringify(body),
    most: MOST_JSON,
    ...rest,
  })
  if (answer.status !== 200)
    throw problemOf(answer)
  return jsonOf(answer) ?? wrong()
}

function urlOf(address: string, path: string): string {
  if (readAddress(address) !== address)
    throw new StorageError('notStorage')
  return exactly(`${address}/v1/${path}`)
}

function wrong(): never {
  throw new StorageError('notStorage')
}
function textAt(from: Json, key: string, most = 200): string {
  const value = from[key]
  return typeof value === 'string' && value.length <= most
    ? value
    : wrong()
}
function numberAt(from: Json, key: string): number {
  const value = from[key]
  return Number.isSafeInteger(value) && Number(value) >= 0
    ? Number(value)
    : wrong()
}
function rowsAt(from: Json, key: string): Json[] {
  const value = from[key]
  return Array.isArray(value) && value.length <= 2000 && value.every(isObject)
    ? value
    : wrong()
}
function idAt(from: Json, key: string, isId: (id: string) => boolean): string {
  const value = textAt(from, key)
  return isId(value)
    ? value
    : wrong()
}

/** The hash as it stands in a header. */
const quoted = (hash: string): string => `"${hash}"`

/** `stop` ends everything but `wait`, which has a signal of its own. */
export function serverStorage(login: ServerLogin, vault: string, stop?: AbortSignal): ServerStorage {
  if (!isVaultId(vault))
    throw new StorageError('notStorage')
  const authorization = `Bearer ${login.token}`
  function fileUrl(device: string): string {
    if (!isDeviceId(device))
      throw new StorageError('notStorage')
    return urlOf(login.address, `vaults/${vault}/files/${device}`)
  }
  function conditionOf(expected: Expected): Record<string, string> {
    // The server refuses to replace what nobody has read.
    if (expected === 'any')
      throw new StorageError('conflict')
    return expected === 'none'
      ? { 'if-none-match': '*' }
      : {
          'if-match': quoted(expected.tag),
        }
  }
  const preparePut = async (device: string, _: Uint8Array, expected: Expected): Promise<PreparedPut> => ({
    url: fileUrl(device),
    headers: {
      authorization,
      'content-type': 'application/octet-stream',
      ...conditionOf(expected),
    },
  })
  const look = () => ask(login, 'GET', `vaults/${vault}`, { signal: stop })
  return {
    async list() {
      const found = await look()
      const files = rowsAt(found, 'files').map(file => ({
        device: idAt(file, 'device', isDeviceId),
        size: numberAt(file, 'size'),
        tag: textAt(file, 'hash'),
        savedMs: numberAt(file, 'time'),
      }))
      if (new Set(files.map(({ device }) => device)).size < files.length)
        wrong()
      return {
        files,
        timeMs: numberAt(found, 'time'),
        cursor: textAt(found, 'cursor'),
        devices: rowsAt(found, 'devices').map(device => ({
          device: idAt(device, 'device', isDeviceId),
          addedBy: device.addedBy === null
            ? null
            : idAt(device, 'addedBy', isDeviceId),
          addedMs: numberAt(device, 'added'),
          seenMs: numberAt(device, 'seen'),
        })),
      }
    },
    unknown: async () => numberAt(await look(), 'objects'),
    async get(device) {
      const answer = await send({
        method: 'GET',
        url: fileUrl(device),
        headers: { authorization },
        most: MAX_FILE + 1,
        signal: stop,
      })
      if (answer.status === 200) {
        return {
          bytes: answer.bytes,
          // A proxy that compresses makes it weak.
          tag: (answer.headers.get('etag') ?? '').replace(/^(?:W\/)?"(.*)"$/, '$1'),
        }
      }
      const problem = problemOf(answer)
      if (problem instanceof StorageError && problem.code === 'gone')
        return null
      throw problem
    },
    async put(device, bytes, expected) {
      const answer = await sendPut(await preparePut(device, bytes, expected), bytes, stop)
      if (answer.status !== 200)
        throw problemOf(answer)
      const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
      if (jsonOf(answer)?.hash !== hash.toBase64({ alphabet: 'base64url', omitPadding: true }))
        wrong()
    },
    preparePut,
    async delete(device, tag) {
      const answer = await send({
        method: 'DELETE',
        url: fileUrl(device),
        headers: {
          authorization,
          'if-match': quoted(tag),
        },
        most: MOST_JSON,
        signal: stop,
      })
      if (answer.status === 200)
        return void (jsonOf(answer) ?? wrong())
      const problem = problemOf(answer)
      if (!(problem instanceof StorageError && problem.code === 'gone'))
        throw problem
    },
    async wait(cursor, signal) {
      const found = await ask(login, 'GET', `vaults/${vault}/changes?after=${encodeURIComponent(cursor)}`, { waitMs: WAITING, signal })
      return textAt(found, 'cursor')
    },
  }
}

// Access. What is in these requests is saved before they are sent, and they can be sent again.

export interface NewAccess {
  device: string
  token: string
}

/** Throws unless a y3p server is at this address. Asked before a secret goes to one that somebody typed. */
export async function findServer(address: string): Promise<void> {
  const found = await ask({ address }, 'GET', 'info').catch((error) => {
    // Another path of the same server says so.
    throw error instanceof StorageError && error.code === 'gone'
      ? new StorageError('notStorage')
      : error
  })
  if (found.name !== 'y3p')
    wrong()
}

/** With an invite, `vault` is the new one. A device code belongs to a vault, and the answer says which. */
export async function join(address: string, code: string, access: NewAccess, vault: string | null): Promise<string> {
  // The server would only say that the request is wrong.
  if (!/^[\w-]{43}$/.test(code))
    throw new ServerRefusal('code')
  const found = await ask({ address }, 'POST', 'join', {
    body: {
      code,
      ...access,
      ...(vault && { vault }),
    },
  })
  const joined = idAt(found, 'vault', isVaultId)
  return vault && joined !== vault
    ? wrong()
    : joined
}

export async function addVault(login: ServerLogin, vault: string, access: NewAccess): Promise<void> {
  await ask(login, 'POST', 'vaults', {
    body: { vault, ...access },
  })
}

/** For this device under its new id, after it was copied. */
export async function addDevice(login: ServerLogin, vault: string, access: NewAccess): Promise<void> {
  await ask(login, 'POST', `vaults/${vault}/devices`, {
    body: { ...access },
  })
}

/** `device`: only this one can use the code. Gives when it ends, by the clock of the server. */
export async function addCode(login: ServerLogin, vault: string, code: string, device: string | null): Promise<number> {
  const found = await ask(login, 'POST', `vaults/${vault}/device-codes`, {
    body: {
      code,
      ...(device && { device }),
    },
  })
  return numberAt(found, 'ends')
}

/** Without a device, everybody but this one. Gives whose access ended. */
export async function endAccess(login: ServerLogin, vault: string, device: string | null): Promise<string[]> {
  const found = await ask(login, 'DELETE', `vaults/${vault}/devices${device
    ? `/${device}`
    : ''}`)
  const { ended } = found
  return Array.isArray(ended) && ended.every(id => typeof id === 'string' && isDeviceId(id))
    ? ended
    : wrong()
}

/** More than anybody has. Whoever adds devices without an end must not keep this going. */
export const MOST_ENDINGS = 20

/** The server does not know this device, such as one that has not followed the vault there. */
export function noneIfGone(error: unknown): string[] {
  if (error instanceof StorageError && error.code === 'gone')
    return []
  throw error
}

/**
 * Ends the access of the devices that the vault has removed, and of those that somebody added who is not one of the
 * others. `leaveOut` gets these before that: nobody may read what they saved, and later the server does not say who
 * they were. Gives the devices that still have access: nobody else can add one.
 */
export async function endAccessOfRemoved(login: ServerLogin, vault: string, inVault: { id: string, removed: boolean }[], leaveOut: (strangers: string[]) => Promise<void>, signal?: AbortSignal): Promise<string[]> {
  const known = new Map(inVault.map(({ id, removed }) => [id, !removed]))
  for (let tries = 0; tries < MOST_ENDINGS; tries++) {
    const { devices } = await serverStorage(login, vault, signal).list()
    const addedBy = new Map(devices.map(one => [one.device, one.addedBy]))
    // `null`: with a code of the owner of the server.
    const isTrusted = (id: string | null, seen: string[] = []): boolean => id === null || (known.get(id)
      ?? (addedBy.has(id) && !seen.includes(id) && isTrusted(addedBy.get(id)!, [...seen, id])))
    const all = devices.map(({ device }) => device)
    const ending = all.filter(id => !isTrusted(id))
    if (!ending.length)
      return all
    const strangers = ending.filter(id => !known.has(id))
    if (strangers.length)
      await leaveOut(strangers)
    for (const id of ending)
      await endAccess(login, vault, id).catch(noneIfGone)
    // One of them can have added another one since the list was made.
  }
  throw new StorageError('busy')
}

export async function deleteVault(login: ServerLogin, vault: string): Promise<void> {
  await ask(login, 'DELETE', `vaults/${vault}`, {
    body: { confirm: vault },
  })
}
