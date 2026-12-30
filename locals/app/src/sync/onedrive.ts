import type { Answer, Json } from './http'
import type { Login } from './login'
import type { Expected, PreparedPut, StorageList, StoredInfo, VaultStorage } from './storage'
import { isSame } from '../bytes'
import { getGiven, isObject, jsonOf, timeOf, waitOf } from './http'
import { Session } from './login'
import { deviceIn, GRAPH, isDeviceId, isVaultId, ONEDRIVE_ROOT, oneDriveFile, oneDriveFolder } from './names'
import { MAX_FILE, StorageError } from './storage'

// OneDrive: `spec/sync.md`, section 7. Whose account a login belongs to, only the sign-in knows.

export interface OneDriveSettings {
  accountId: string
  /** For people. */
  accountName: string
}

/** The only thing that y3p may do there: use its own folder. */
export const ONEDRIVE_SCOPE = 'Files.ReadWrite.AppFolder'

const MOST_NAMES = 1000
const MOST_PAGES = 100
const MOST_JSON = 1024 * 1024

function never(): never {
  throw new StorageError('notStorage')
}

function problemOf(answer: Answer): StorageError {
  const { status } = answer
  const error = jsonOf(answer)?.error
  const code = isObject(error)
    ? error.code
    : null
  if (status === 507 || code === 'quotaLimitReached')
    return new StorageError('full')
  if (status === 429 || status === 423 || status >= 500 || code === 'activityLimitReached')
    return new StorageError('busy', waitOf(answer))
  if (status === 401 || status === 403)
    return new StorageError('refused')
  return new StorageError('notStorage')
}

/** Whether OneDrive itself says so, and not somebody on the way. */
const isMissing = (answer: Answer): boolean => answer.status === 404 && isObject(jsonOf(answer)?.error)

function infoOf(device: string, item: Json): StoredInfo {
  const { size, eTag, lastModifiedDateTime } = item
  // The tag goes into a header.
  if (!isObject(item.file) || typeof size !== 'number' || !Number.isSafeInteger(size) || size < 0
    || typeof eTag !== 'string' || !/^[\x21-\x7E]{1,200}$/.test(eTag)) {
    return never()
  }
  return {
    device,
    size,
    tag: eTag,
    savedMs: Date.parse(String(lastModifiedDateTime)) || null,
  }
}

/** The login goes only to the same list. */
function nextPage(next: unknown, list: string): string {
  const url = typeof next === 'string'
    ? URL.parse(next)
    : null
  return url && url.origin + url.pathname === list && !url.username && !url.password
    ? url.href
    : never()
}

class OneDrive {
  readonly session: Session
  constructor(login: Login, readonly signal?: AbortSignal) {
    this.session = new Session(login, signal)
  }

  ask(method: 'GET' | 'POST' | 'PUT' | 'DELETE', url: string, { headers, body, most = MOST_JSON }: { headers?: Record<string, string>, body?: string | Uint8Array<ArrayBuffer>, most?: number } = {}): Promise<Answer> {
    return this.session.send({ method, url, headers, body, most })
  }

  /** `null` if nothing is there. */
  async item(url: string): Promise<Json | null> {
    const answer = await this.ask('GET', url)
    if (isMissing(answer))
      return null
    if (answer.status !== 200)
      throw problemOf(answer)
    return jsonOf(answer) ?? never()
  }

  /** Everything in a folder. */
  async children(folder: string): Promise<{ items: (Json & { name: string })[], timeMs: number | null }> {
    const list = `${folder}/children`
    const items = new Map<string, Json & { name: string }>()
    const seen = new Set<string>()
    let url = `${list}?$select=name,size,eTag,lastModifiedDateTime,file,folder`
    for (let page = 0; page < MOST_PAGES; page++) {
      seen.add(url)
      const answer = await this.ask('GET', url)
      if (isMissing(answer))
        throw new StorageError('gone')
      if (answer.status !== 200)
        throw problemOf(answer)
      const { value, '@odata.nextLink': next } = jsonOf(answer) ?? never()
      if (!Array.isArray(value))
        return never()
      for (const item of value as unknown[]) {
        if (!isObject(item) || typeof item.name !== 'string' || items.has(item.name) || items.size >= MOST_NAMES)
          return never()
        items.set(item.name, { ...item, name: item.name })
      }
      if (next === undefined) {
        return {
          items: [
            ...items.values(),
          ],
          // Microsoft does not let an extension see it, unless that has the permission for the host.
          timeMs: timeOf(answer),
        }
      }
      url = nextPage(next, list)
      if (seen.has(url))
        return never()
    }
    return never()
  }

  /** The id of the folder of a vault, or of what is at another address. Throws `gone` if no folder is there. */
  async folder(vault: string, url = oneDriveFolder(vault)): Promise<string> {
    const found = await this.item(url)
    if (!found || !isObject(found.folder))
      throw new StorageError('gone')
    return typeof found.id === 'string' && /^[\w!-]{1,200}$/.test(found.id)
      ? found.id
      : never()
  }

  /** `null` if the file went meanwhile. `given`: what OneDrive says is the address of its bytes. */
  async download(file: string, given: unknown): Promise<Uint8Array<ArrayBuffer> | null> {
    let problem: unknown
    if (typeof given === 'string') {
      try {
        const answer = await getGiven(given, MAX_FILE + 1, this.signal)
        if (answer.status === 200)
          return answer.bytes
        // Not our login was refused.
        problem = new StorageError(answer.status === 429 || answer.status >= 500
          ? 'busy'
          : 'notStorage', waitOf(answer))
      }
      catch (error) {
        this.signal?.throwIfAborted()
        problem = error
      }
    }
    // Until now, this is a redirect, which nobody follows. Microsoft ends the addresses above from April 2027 on, and
    // then it gives the file here.
    const answer = await this.ask('GET', `${file}:/content`, { most: MAX_FILE + 1 }).catch((error) => {
      this.signal?.throwIfAborted()
      throw problem ?? error
    })
    if (isMissing(answer))
      return null
    if (answer.status !== 200)
      throw problemOf(answer)
    return answer.bytes
  }
}

/** Makes the folder of this vault, if there is none. Only for whoever connects it. */
export async function newOneDriveFolder(login: Login, vault: string, signal?: AbortSignal): Promise<void> {
  if (!isVaultId(vault))
    return never()
  const drive = new OneDrive(login, signal)
  // Asking for the folder of y3p makes it. OneDrive makes others only in a folder with an id: 400 with its name.
  const root = await drive.folder(vault, ONEDRIVE_ROOT)
  const answer = await drive.ask('POST', `${GRAPH}/v1.0/me/drive/items/${root}/children`, {
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      'name': vault,
      'folder': {},
      '@microsoft.graph.conflictBehavior': 'fail',
    }),
  })
  // 409: it is there already.
  if (![200, 201, 409].includes(answer.status))
    throw problemOf(answer)
  await drive.folder(vault)
}

/** The vaults in the account, at most 20, for somebody who has only the kit. */
export async function oneDriveVaults(login: Login, signal?: AbortSignal): Promise<string[]> {
  const { items } = await new OneDrive(login, signal).children(ONEDRIVE_ROOT)
  return items.filter(({ name, folder }) => isObject(folder) && isVaultId(name)).map(({ name }) => name).slice(0, 20)
}

export function oneDriveStorage(vault: string, login: Login, signal?: AbortSignal): VaultStorage {
  if (!isVaultId(vault))
    return never()
  const drive = new OneDrive(login, signal)
  const nameOf = (device: string): string => isDeviceId(device)
    ? oneDriveFile(vault, device)
    : never()

  /** `null` if there is no file, or no folder. */
  async function look(device: string): Promise<StoredInfo & { given: unknown } | null> {
    const item = await drive.item(nameOf(device))
    if (!item)
      return null
    // OneDrive takes a name in upper case for the same one.
    if (item.name !== `${device}.y3p`)
      return never()
    return {
      ...infoOf(device, item),
      given: item['@microsoft.graph.downloadUrl'],
    }
  }

  async function get(device: string) {
    for (let again = false; ; again = true) {
      const file = await look(device)
      if (!file) {
        await drive.folder(vault)
        return null
      }
      const bytes = await drive.download(nameOf(device), file.given)
      if (bytes?.length === Math.min(file.size, MAX_FILE + 1))
        return { bytes, tag: file.tag }
      // Its device can have saved it in between. Otherwise it was cut off.
      if (again)
        return never()
    }
  }

  /** The file that is there now, if it is the expected one. */
  async function lookFor(device: string, bytes: Uint8Array, expected: Expected): Promise<StoredInfo | null> {
    if (bytes.length > MAX_FILE)
      throw new StorageError('tooLarge')
    const file = await look(device)
    if (expected !== 'any' && file?.tag !== (expected === 'none'
      ? undefined
      : expected.tag)) {
      // Not if the folder is gone.
      if (!file)
        await drive.folder(vault)
      throw new StorageError('conflict')
    }
    return file
  }

  // Without the condition, a write would make a file again that went, and its folder.
  const replacing = ({ tag }: StoredInfo) => ({ 'content-type': 'application/octet-stream', 'if-match': tag })

  return {
    async list(): Promise<StorageList> {
      const { items, timeMs } = await drive.children(`${oneDriveFolder(vault)}:`)
      return {
        files: items.flatMap((item) => {
          const device = deviceIn(item.name)
          return device
            ? infoOf(device, item)
            : []
        }),
        timeMs,
      }
    },

    async unknown() {
      const { items } = await drive.children(`${oneDriveFolder(vault)}:`)
      return items.filter(({ name }) => !deviceIn(name)).length
    },

    get,

    async put(device, bytes, expected) {
      const file = await lookFor(device, bytes, expected)
      const answer = file
        ? await drive.ask('PUT', `${nameOf(device)}:/content`, {
            headers: replacing(file),
            body: bytes,
          })
        // In the folder with this id: a path would make the folder again if it went.
        : await drive.ask('PUT', `${GRAPH}/v1.0/me/drive/items/${await drive.folder(vault)}:/${device}.y3p:/content?@microsoft.graph.conflictBehavior=fail`, {
            headers: { 'content-type': 'application/octet-stream' },
            body: bytes,
          })
      if (isMissing(answer) || answer.status === 409 || answer.status === 412)
        throw new StorageError('conflict')
      if (answer.status !== 200 && answer.status !== 201)
        throw problemOf(answer)
      const { name, size } = jsonOf(answer) ?? never()
      // OneDrive has only a checksum of its own, so this looks at the file itself.
      const stored = name === `${device}.y3p` && size === bytes.length
        ? await get(device)
        : null
      if (!stored || !isSame(stored.bytes, bytes))
        throw new StorageError('conflict')
    },

    /** Only over a file that is there. For a new one, the answer has to be looked at. */
    async preparePut(device, bytes, expected): Promise<PreparedPut | null> {
      if (expected === 'none')
        return null
      const file = await lookFor(device, bytes, expected)
      return file && {
        url: `${nameOf(device)}:/content`,
        headers: {
          ...replacing(file),
          authorization: `Bearer ${await drive.session.token()}`,
        },
      }
    },

    async delete(device, tag) {
      const answer = await drive.ask('DELETE', nameOf(device), {
        headers: tag
          ? { 'if-match': tag }
          : {},
      })
      if (isMissing(answer))
        await drive.folder(vault)
      else if (answer.status === 412)
        throw new StorageError('conflict')
      else if (answer.status !== 200 && answer.status !== 204)
        throw problemOf(answer)
    },
  }
}
