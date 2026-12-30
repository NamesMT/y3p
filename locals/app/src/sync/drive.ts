import type { Answer, Json } from './http'
import type { Login } from './login'
import type { PreparedPut, StorageList, StoredInfo, VaultStorage } from './storage'
import { isObject, jsonOf, sumOf, timeOf, waitOf } from './http'
import { Session } from './login'
import { deviceIn, GOOGLE, isDeviceId, isVaultId } from './names'
import { MAX_FILE, StorageError } from './storage'

// Google Drive: `spec/sync.md`, section 6.

export interface DriveSettings {
  accountId: string
  /** For people. */
  accountName: string
  /** Of the folder of the vault. */
  folderId: string
}

/** The only thing that y3p may do there: use the files that it made itself. */
export const SCOPE = 'https://www.googleapis.com/auth/drive.file'

const FILES = '/drive/v3/files'
const FOLDER = 'application/vnd.google-apps.folder'
const TOP = 'y3p'
const MOST_NAMES = 1000
const MOST_PAGES = 100
const MOST_JSON = 1024 * 1024

interface DriveFile {
  id: string
  name: string
  size: number
  /** Empty if Drive does not say it. */
  sum: string
  created: number
  modified: number | null
}

function never(): never {
  throw new StorageError('notStorage')
}

function reasonOf(answer: Answer): unknown {
  const error = jsonOf(answer)?.error
  const first: unknown = isObject(error) && Array.isArray(error.errors)
    ? error.errors[0]
    : null
  return isObject(first)
    ? first.reason
    : null
}

const BUSY = ['rateLimitExceeded', 'userRateLimitExceeded', 'dailyLimitExceeded']

function problemOf(answer: Answer): StorageError {
  const { status } = answer
  const reason = reasonOf(answer)
  if (status === 429 || status >= 500 || (status === 403 && BUSY.includes(reason as string)))
    return new StorageError('busy', waitOf(answer))
  if (status === 403 && reason === 'storageQuotaExceeded')
    return new StorageError('full')
  if (status === 401 || status === 403)
    return new StorageError('refused')
  return new StorageError('notStorage')
}

/** Ids go into addresses and questions. */
const isId = (id: unknown): id is string => typeof id === 'string' && /^[\w-]{1,200}$/.test(id)

function fileOf(value: unknown): DriveFile {
  if (!isObject(value) || !isId(value.id) || typeof value.name !== 'string')
    return never()
  const { id, name, size, sha256Checksum, createdTime, modifiedTime } = value
  return {
    id,
    name,
    size: Number(size ?? 0) || 0,
    sum: typeof sha256Checksum === 'string'
      ? sha256Checksum
      : '',
    created: Date.parse(String(createdTime)) || 0,
    modified: Date.parse(String(modifiedTime)) || null,
  }
}

/** The one that counts first, for every client. */
function older(a: DriveFile, b: DriveFile): number {
  return a.created - b.created || (a.id < b.id
    ? -1
    : 1)
}

class Drive {
  readonly session: Session
  constructor(login: Login, signal?: AbortSignal) {
    this.session = new Session(login, signal)
  }

  ask(method: 'GET' | 'POST' | 'PATCH' | 'DELETE', path: string, query: Record<string, string>, { type, body, most = MOST_JSON }: { type?: string, body?: string | Uint8Array<ArrayBuffer>, most?: number } = {}): Promise<Answer> {
    return this.session.send({
      method,
      url: `${GOOGLE}${path}?${new URLSearchParams(query)}`,
      headers: type
        ? { 'content-type': type }
        : {},
      body,
      most,
    })
  }

  async json(method: 'GET' | 'POST', path: string, query: Record<string, string>, body?: Json): Promise<{ json: Json, timeMs: number | null }> {
    const answer = await this.ask(method, path, query, body && {
      type: 'application/json',
      body: JSON.stringify(body),
    })
    if (answer.status !== 200)
      throw problemOf(answer)
    return {
      json: jsonOf(answer) ?? never(),
      timeMs: timeOf(answer),
    }
  }

  /** All that match, the one that counts first. Everything in the trash is left out. */
  async find(question: string): Promise<{ files: DriveFile[], timeMs: number | null }> {
    const files: DriveFile[] = []
    const tokens = new Set<string>()
    let token = ''
    for (let page = 0; page < MOST_PAGES; page++) {
      const { json, timeMs } = await this.json('GET', FILES, {
        q: `${question} and trashed = false`,
        fields: 'incompleteSearch,nextPageToken,files(id,name,size,sha256Checksum,createdTime,modifiedTime)',
        pageSize: '1000',
        ...(token && { pageToken: token }),
      })
      if (!Array.isArray(json.files) || json.incompleteSearch === true)
        return never()
      files.push(...json.files.map(fileOf))
      // One of them would be taken for a leftover of the other, and go.
      if (files.length > MOST_NAMES || new Set(files.map(({ id }) => id)).size !== files.length)
        return never()
      const next = json.nextPageToken ?? ''
      if (next === '') {
        return {
          files: files.sort(older),
          timeMs,
        }
      }
      if (typeof next !== 'string' || tokens.has(next))
        return never()
      tokens.add(next)
      token = next
    }
    return never()
  }

  /** Throws `gone` if it is not there, in the trash, or something else. */
  async checkFolder(id: string): Promise<void> {
    const answer = await this.ask('GET', `${FILES}/${id}`, { fields: 'id,mimeType,trashed' })
    if (answer.status === 404)
      throw new StorageError('gone')
    if (answer.status !== 200)
      throw problemOf(answer)
    const folder = jsonOf(answer) ?? never()
    if (folder.mimeType !== FOLDER || folder.trashed !== false)
      throw new StorageError('gone')
  }

  /** The oldest folder with this name, wherever the user has put it: every device must find the same one. */
  async oldest(name: string): Promise<string | null> {
    const { files } = await this.find(`name = '${name}' and mimeType = '${FOLDER}'`)
    return files.find(file => file.name === name)?.id ?? null
  }

  async makeFolder(name: string, parent: string | null): Promise<string> {
    const { json } = await this.json('POST', FILES, { fields: 'id,name' }, {
      name,
      mimeType: FOLDER,
      ...(parent && {
        parents: [parent],
      }),
    })
    return fileOf(json).id
  }
}

async function accountOf(drive: Drive): Promise<{ id: string, name: string }> {
  const { json: { user } } = await drive.json('GET', '/drive/v3/about', { fields: 'user(permissionId,emailAddress)' })
  if (!isObject(user) || !isId(user.permissionId))
    return never()
  return {
    id: user.permissionId,
    name: typeof user.emailAddress === 'string'
      ? user.emailAddress.slice(0, 320)
      : '',
  }
}

export const driveAccount = (login: Login, signal?: AbortSignal): Promise<{ id: string, name: string }> => accountOf(new Drive(login, signal))

/** Where to keep this vault, for whoever connects it. Takes the folder that is there. */
export async function newDriveFolder(login: Login, vault: string, signal?: AbortSignal): Promise<DriveSettings> {
  if (!isVaultId(vault))
    return never()
  const drive = new Drive(login, signal)
  const { id, name } = await accountOf(drive)
  let folderId = await drive.oldest(vault)
  if (!folderId) {
    const made = await drive.makeFolder(vault, await drive.oldest(TOP) ?? await drive.makeFolder(TOP, null))
    // Another device can have made one at the same moment.
    folderId = await drive.oldest(vault) ?? made
  }
  return { accountId: id, accountName: name, folderId }
}

/** The vaults in the account, at most 20, for somebody who has only the kit. */
export async function driveVaults(login: Login, signal?: AbortSignal): Promise<{ vault: string, folderId: string }[]> {
  const { files } = await new Drive(login, signal).find(`mimeType = '${FOLDER}'`)
  const vaults = new Map<string, string>()
  for (const { id, name } of files) {
    if (isVaultId(name) && !vaults.has(name))
      vaults.set(name, id)
  }
  return [...vaults].slice(0, 20).map(([vault, folderId]) => ({ vault, folderId }))
}

export function driveStorage({ accountId, folderId }: DriveSettings, login: Login, signal?: AbortSignal): VaultStorage {
  const drive = new Drive(login, signal)
  if (!isId(folderId))
    return never()
  let account: Promise<void> | null = null
  /** Before anything is read or written. */
  function checkAccount(): Promise<void> {
    return account ??= accountOf(drive).then((found) => {
      if (found.id !== accountId)
        throw new StorageError('account')
    })
  }

  async function inFolder(): ReturnType<Drive['find']> {
    await checkAccount()
    const found = await drive.find(`'${folderId}' in parents`)
    await drive.checkFolder(folderId)
    return found
  }

  /** The files of a device, the one that counts first. Not from an earlier list: that one can be in the trash now. */
  async function filesOf(device: string): Promise<DriveFile[]> {
    if (!isDeviceId(device))
      return never()
    await checkAccount()
    const { files } = await drive.find(`'${folderId}' in parents and name = '${device}.y3p'`)
    const found = files.filter(({ name }) => name === `${device}.y3p`)
    // Drive says the same if there is no folder.
    if (!found.length)
      await drive.checkFolder(folderId)
    return found
  }

  async function write(answer: Answer, bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    // It was deleted meanwhile.
    if (answer.status === 404)
      throw new StorageError('conflict')
    if (answer.status !== 200)
      throw problemOf(answer)
    const stored = jsonOf(answer) ?? never()
    if (stored.trashed !== false || stored.sha256Checksum !== await sumOf(bytes))
      throw new StorageError('conflict')
  }

  return {
    async list(): Promise<StorageList> {
      const { files, timeMs } = await inFolder()
      const counted = new Map<string, StoredInfo>()
      for (const { name, size, sum, modified } of files) {
        const device = deviceIn(name)
        if (device && !counted.has(device)) {
          counted.set(device, {
            device,
            size,
            tag: sum,
            savedMs: modified,
          })
        }
      }
      return {
        files: [
          ...counted.values(),
        ],
        timeMs,
      }
    },

    unknown: async () => (await inFolder()).files.filter(({ name }) => !deviceIn(name)).length,

    async get(device) {
      const [file] = await filesOf(device)
      if (!file)
        return null
      const answer = await drive.ask('GET', `${FILES}/${file.id}`, { alt: 'media' }, { most: MAX_FILE + 1 })
      if (answer.status === 404)
        return null
      if (answer.status !== 200)
        throw problemOf(answer)
      return {
        bytes: answer.bytes,
        tag: await sumOf(answer.bytes),
      }
    },

    async put(device, bytes, expected) {
      if (bytes.length > MAX_FILE)
        throw new StorageError('tooLarge')
      const [file, ...others] = await filesOf(device)
      if (expected !== 'any' && (expected === 'none'
        ? !!file
        : !file || (!!file.sum && file.sum !== expected.tag))) {
        throw new StorageError('conflict')
      }
      const fields = 'id,trashed,sha256Checksum'
      if (file) {
        await write(await drive.ask('PATCH', `/upload${FILES}/${file.id}`, { uploadType: 'media', fields }, {
          type: 'application/octet-stream',
          body: bytes,
        }), bytes)
      }
      else {
        const edge = crypto.getRandomValues(new Uint8Array(16)).toHex()
        const about = JSON.stringify({
          name: `${device}.y3p`,
          parents: [folderId],
        })
        const body = await new Blob([
          `--${edge}\r\ncontent-type: application/json; charset=UTF-8\r\n\r\n${about}\r\n--${edge}\r\ncontent-type: application/octet-stream\r\n\r\n`,
          bytes,
          `\r\n--${edge}--`,
        ]).bytes()
        await write(await drive.ask('POST', `/upload${FILES}`, { uploadType: 'multipart', fields }, {
          type: `multipart/related; boundary=${edge}`,
          body,
        }), bytes)
      }
      // From tries whose answer got lost.
      for (const { id } of others)
        await remove(id)
    },

    /** Only over a file that is there. For a new one, the answer has to be looked at. */
    async preparePut(device, bytes, expected): Promise<PreparedPut | null> {
      if (bytes.length > MAX_FILE)
        throw new StorageError('tooLarge')
      const [file, ...others] = await filesOf(device)
      if (!file || others.length || expected === 'none')
        return null
      if (expected !== 'any' && file.sum && file.sum !== expected.tag)
        throw new StorageError('conflict')
      return {
        method: 'PATCH',
        url: `${GOOGLE}/upload${FILES}/${file.id}?uploadType=media`,
        headers: {
          'authorization': `Bearer ${await drive.session.token()}`,
          'content-type': 'application/octet-stream',
        },
      }
    },

    async delete(device, tag) {
      const files = await filesOf(device)
      if (files[0]?.sum && tag && files[0].sum !== tag)
        throw new StorageError('conflict')
      for (const { id } of files)
        await remove(id)
    },
  }

  /** Into the trash: Drive knows no conditions, so somebody can have saved there a moment ago. */
  async function remove(id: string): Promise<void> {
    const answer = await drive.ask('PATCH', `${FILES}/${id}`, { fields: 'id' }, {
      type: 'application/json',
      body: JSON.stringify({ trashed: true }),
    })
    if (![200, 404].includes(answer.status))
      throw problemOf(answer)
  }
}
