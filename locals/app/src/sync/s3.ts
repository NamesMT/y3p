import type { Answer } from './http'
import type { Expected, PreparedPut, StorageList, StoredInfo, VaultStorage } from './storage'
import type { Element } from './xml'
import { isSame } from '../bytes'
import { send, sendPut, textOf, timeOf, waitOf } from './http'
import { deviceOf, exactly, fileName, isDeviceId, isFolder, isVaultId, readAddress, vaultPrefix } from './names'
import { queryOf, sign } from './sign'
import { MAX_FILE, StorageError } from './storage'
import { all, readXml, textIn } from './xml'

// S3-compatible storage: `spec/sync.md`, section 4.

export interface S3Settings {
  address: string
  region: string
  bucket: string
  /** Empty without a folder. */
  folder: string
  keyId: string
  secret: string
  pathStyle: boolean
}

const MOST_NAMES = 1000
/** Services may give fewer names in each page than were asked for. */
const MOST_PAGES = 100
/** S3 allows 15 minutes. */
const MOST_CLOCK = 14 * 60_000
const MOST_XML = 1024 * 1024
const NOTHING = new Uint8Array()

/** What is wrong with the settings that a user typed, or `null`. */
export function wrongSetting({ address, region, bucket, folder, keyId, secret, pathStyle }: S3Settings): keyof S3Settings | null {
  if (!readAddress(address))
    return 'address'
  if (!/^[\da-z-]{1,50}$/i.test(region))
    return 'region'
  if (!/^[\da-z][\da-z.-]{1,61}[\da-z]$/.test(bucket) || bucket.includes('..') || (!pathStyle && bucket.includes('.')))
    return 'bucket'
  // Such as an IP address with the bucket before it.
  if (!readAddress(bucketAddress({ address, bucket, pathStyle })))
    return 'pathStyle'
  if (!isFolder(folder))
    return 'folder'
  // Both end up in a header.
  if (!/^[\x21-\x7E]{1,1024}$/.test(keyId) || /[/,]/.test(keyId))
    return 'keyId'
  return /^[\x21-\x7E]{1,1024}$/.test(secret)
    ? null
    : 'secret'
}

/** The address of the bucket, without `/` at the end. */
export function bucketAddress({ address, bucket, pathStyle }: Pick<S3Settings, 'address' | 'bucket' | 'pathStyle'>): string {
  const base = readAddress(address)!
  if (pathStyle)
    return `${base}/${bucket}`
  const { protocol, host, pathname } = new URL(base)
  return `${protocol}//${bucket}.${host}${pathname.replace(/\/$/, '')}`
}

export const objectAddress = (settings: S3Settings, name: string): string => `${bucketAddress(settings)}/${name}`

/** Of one page. With `/` as the delimiter, the answer has only the next parts of the names. */
export function listAddress(settings: S3Settings, prefix: string, delimiter: '' | '/', token: string): string {
  const query = queryOf({
    'encoding-type': 'url',
    'list-type': '2',
    'max-keys': '1000',
    prefix,
    ...(delimiter && { delimiter }),
    ...(token && { 'continuation-token': token }),
  })
  const url = new URL(bucketAddress(settings))
  url.search = query
  return url.href
}

function codeOf({ bytes }: Answer): string | null {
  try {
    const xml = readXml(textOf(bytes) ?? '')
    return xml.name === 'Error'
      ? textIn(xml, 'Code')
      : null
  }
  catch {
    return null
  }
}

/** What went wrong, by the status and the code in the answer. */
function problemOf(answer: Answer): StorageError {
  const { status } = answer
  const code = codeOf(answer)
  const now = timeOf(answer)
  if (code === 'NoSuchBucket')
    return new StorageError('gone')
  // Some services have other words for it.
  if (code === 'RequestTimeTooSkewed' || ([400, 401, 403].includes(status) && now !== null && Math.abs(now - Date.now()) > MOST_CLOCK))
    return new StorageError('clock')
  if (code === 'AuthorizationHeaderMalformed')
    return new StorageError('region')
  // Before the status, which can be 403.
  if (status === 507 || code === 'QuotaExceeded')
    return new StorageError('full')
  if (status === 401 || status === 403)
    return new StorageError('refused')
  if (status === 409 || status === 412)
    return new StorageError('conflict')
  if (status === 413 || code === 'EntityTooLarge')
    return new StorageError('tooLarge')
  if (status === 429 || status >= 500 || code === 'RequestTimeout')
    return new StorageError('busy', waitOf(answer))
  return new StorageError('notStorage')
}

class Bucket {
  constructor(readonly settings: S3Settings, readonly signal?: AbortSignal) {
    if (wrongSetting(settings))
      throw new StorageError('notStorage')
  }

  async prepare(method: string, name: string, headers: Record<string, string>, body: Uint8Array<ArrayBuffer>): Promise<PreparedPut> {
    const url = exactly(objectAddress(this.settings, name))
    return { url, headers: await sign(this.settings, method, url, headers, body) }
  }

  async #ask(method: 'GET' | 'DELETE', name: string, most: number): Promise<Answer> {
    return await send({
      method,
      most,
      signal: this.signal,
      ...await this.prepare(method, name, {}, NOTHING),
    })
  }

  async get(name: string): Promise<{ bytes: Uint8Array<ArrayBuffer>, tag: string } | null> {
    const answer = await this.#ask('GET', name, MAX_FILE + 1)
    if (answer.status === 200)
      return { bytes: answer.bytes, tag: answer.headers.get('etag') ?? '' }
    const problem = answer.status === 404 && isMissing(answer)
      ? null
      : problemOf(answer)
    if (problem)
      throw problem
    return null
  }

  async put(name: string, bytes: Uint8Array<ArrayBuffer>, headers: Record<string, string>): Promise<void> {
    accepted(await sendPut(await this.prepare('PUT', name, headers, bytes), bytes, this.signal))
  }

  async delete(name: string): Promise<void> {
    const answer = await this.#ask('DELETE', name, MOST_XML)
    if (![200, 204].includes(answer.status) && !(answer.status === 404 && isMissing(answer)))
      throw problemOf(answer)
  }

  /** All names under this prefix, or with `/` only the next parts. More than `most` give `notStorage`. */
  async list(prefix: string, delimiter: '' | '/' = '', most = MOST_NAMES): Promise<{ objects: Element[], prefixes: string[], timeMs: number | null, isWhole: boolean }> {
    const objects: Element[] = []
    const prefixes: string[] = []
    const tokens = new Set<string>()
    let timeMs: number | null = null
    let token = ''
    for (let page = 0; page < MOST_PAGES; page++) {
      const url = listAddress(this.settings, prefix, delimiter, token)
      const headers = await sign(this.settings, 'GET', url, {}, NOTHING)
      const answer = await send({
        method: 'GET',
        url,
        headers,
        most: MOST_XML + 1,
        signal: this.signal,
      })
      if (answer.status !== 200)
        throw problemOf(answer)
      const text = textOf(answer.bytes)
      if (answer.bytes.length > MOST_XML || text === null)
        throw new StorageError('notStorage')
      const xml = readXml(text)
      if (xml.name !== 'ListBucketResult')
        throw new StorageError('notStorage')
      const isEncoded = textIn(xml, 'EncodingType') === 'url'
      objects.push(...all(xml, 'Contents').map(object => named(object, isEncoded)))
      prefixes.push(...all(xml, 'CommonPrefixes').map(found => decoded(textIn(found, 'Prefix'), isEncoded)))
      timeMs = timeOf(answer)
      const next = textIn(xml, 'NextContinuationToken') ?? ''
      const isLast = !next && ['false', null].includes(textIn(xml, 'IsTruncated'))
      if (isLast || objects.length + prefixes.length > most) {
        return {
          objects,
          prefixes,
          timeMs,
          isWhole: isLast && objects.length + prefixes.length <= most,
        }
      }
      if (!next || textIn(xml, 'IsTruncated') !== 'true' || tokens.has(next))
        throw new StorageError('notStorage')
      tokens.add(next)
      token = next
    }
    throw new StorageError('notStorage')
  }
}

function accepted(answer: Answer): void {
  // The one that had to be there is gone.
  if (answer.status === 404 && codeOf(answer) === 'NoSuchKey')
    throw new StorageError('conflict')
  if (![200, 201, 204].includes(answer.status))
    throw problemOf(answer)
}

/** Whether only the object is missing, and not the bucket or the whole service. */
function isMissing({ bytes }: Answer): boolean {
  if (!bytes.length)
    return true
  try {
    const xml = readXml(textOf(bytes) ?? '')
    return xml.name === 'Error' && ['NoSuchKey', null].includes(textIn(xml, 'Code'))
  }
  catch {
    return false
  }
}

function decoded(text: string | null, isEncoded: boolean): string {
  if (text === null)
    throw new StorageError('notStorage')
  try {
    return isEncoded
      ? decodeURIComponent(text.replaceAll('+', ' '))
      : text
  }
  catch {
    throw new StorageError('notStorage')
  }
}

function named(object: Element, isEncoded: boolean): Element {
  return {
    ...object,
    text: decoded(textIn(object, 'Key'), isEncoded),
  }
}

function infoOf(prefix: string, object: Element): StoredInfo | null {
  const device = deviceOf(prefix, object.text)
  if (!device)
    return null
  const size = textIn(object, 'Size') ?? ''
  if (!/^\d{1,15}$/.test(size))
    throw new StorageError('notStorage')
  return {
    device,
    size: Number(size),
    tag: textIn(object, 'ETag') ?? '',
    savedMs: Date.parse(textIn(object, 'LastModified') ?? '') || null,
  }
}

/** `conditions`: whether the service obeyed them at `testS3`. */
export function s3Storage(settings: S3Settings, vault: string, conditions: boolean, signal?: AbortSignal): VaultStorage {
  const bucket = new Bucket(settings, signal)
  if (!isVaultId(vault))
    throw new StorageError('notStorage')
  const prefix = vaultPrefix(settings.folder, vault)
  function nameOf(device: string): string {
    if (!isDeviceId(device))
      throw new StorageError('notStorage')
    return fileName(prefix, device)
  }
  const preparePut = (device: string, bytes: Uint8Array<ArrayBuffer>, expected: Expected): Promise<PreparedPut> =>
    bucket.prepare('PUT', nameOf(device), conditions
      ? conditionOf(expected)
      : {}, bytes)
  return {
    async list(): Promise<StorageList> {
      const found = await bucket.list(`${prefix}devices/`)
      if (!found.isWhole)
        throw new StorageError('notStorage')
      const files = found.objects.map(object => infoOf(prefix, object)).filter(file => file !== null)
      if (new Set(files.map(({ device }) => device)).size < files.length)
        throw new StorageError('notStorage')
      return {
        files,
        timeMs: found.timeMs,
      }
    },
    async unknown() {
      const { objects } = await bucket.list(prefix)
      return objects.filter(({ text }) => !deviceOf(prefix, text)).length
    },
    get: device => bucket.get(nameOf(device)),
    async put(device, bytes, expected) {
      accepted(await sendPut(await preparePut(device, bytes, expected), bytes, signal))
    },
    preparePut,
    delete: device => bucket.delete(nameOf(device)),
    async tidy() {
      const { objects } = await bucket.list(`${prefix}test-`)
      for (const { text } of objects) {
        if (/^test-[\da-f]{32}$/.test(text.slice(prefix.length)))
          await bucket.delete(text)
      }
    },
  }
}

function conditionOf(expected: Expected): Record<string, string> {
  if (expected === 'any')
    return {}
  if (expected === 'none')
    return { 'if-none-match': '*' }
  // Without a tag there is nothing to compare.
  return expected.tag
    ? { 'if-match': expected.tag }
    : {}
}

/** The vaults in the folder, at most 20, for somebody who has only the kit. */
export async function s3Vaults(settings: S3Settings): Promise<{ vaults: string[], isWhole: boolean }> {
  const start = settings.folder && `${settings.folder}/`
  const { prefixes, isWhole } = await new Bucket(settings).list(start, '/')
  const vaults = prefixes
    .filter(prefix => prefix.startsWith(start) && prefix.endsWith('/'))
    .map(prefix => prefix.slice(start.length, -1))
    .filter(isVaultId)
  return {
    vaults: vaults.slice(0, 20),
    isWhole: isWhole && vaults.length <= 20,
  }
}

/** Whether what is written to one of them is in the other: the same bucket can have two addresses. */
export async function isSameBucket(a: S3Settings, b: S3Settings, vault: string): Promise<boolean> {
  const [here, there] = [a, b].map(settings => new Bucket(settings)) as [Bucket, Bucket]
  const id = `test-${crypto.getRandomValues(new Uint8Array(16)).toHex()}`
  const [name, sameName] = [a, b].map(({ folder }) => vaultPrefix(folder, vault) + id) as [string, string]
  try {
    await here.put(name, crypto.getRandomValues(new Uint8Array(32)), {})
    return await there.get(sameName) !== null
  }
  finally {
    await here.delete(name).catch(() => {})
  }
}

/**
 * Writes, reads, lists and deletes an object of our own beside the files of the vault. Throws if the vault could
 * not be kept there. Gives whether the service obeys conditions: then two copies of a device cannot replace each
 * other's file.
 */
export async function testS3(settings: S3Settings, vault: string): Promise<{ conditions: boolean }> {
  const bucket = new Bucket(settings)
  const prefix = vaultPrefix(settings.folder, vault)
  const name = `${prefix}test-${crypto.getRandomValues(new Uint8Array(16)).toHex()}`
  const [first, second] = [32, 48].map(length => crypto.getRandomValues(new Uint8Array(length))) as [Uint8Array<ArrayBuffer>, Uint8Array<ArrayBuffer>]
  const isThere = async (bytes: Uint8Array): Promise<string | null> => {
    const found = await bucket.get(name)
    return found && isSame(found.bytes, bytes)
      ? found.tag
      : null
  }
  /** Whether this is refused and changes nothing. */
  const isRefused = async (headers: Record<string, string>): Promise<boolean> => {
    try {
      await bucket.put(name, second, headers)
    }
    catch (error) {
      if (error instanceof StorageError && ['conflict', 'notStorage', 'busy'].includes(error.code))
        return error.code === 'conflict' && await isThere(first) !== null
      throw error
    }
    return false
  }
  // Writing into a bucket that is not there gives an error without a meaning from some.
  await bucket.list(name)
  try {
    const isNewTaken = await bucket.put(name, first, { 'if-none-match': '*' }).then(() => true, (error) => {
      if (error instanceof StorageError && ['conflict', 'notStorage', 'busy'].includes(error.code))
        return false
      throw error
    })
    if (!isNewTaken)
      await bucket.put(name, first, {})
    const tag = await isThere(first)
    const { objects } = await bucket.list(name)
    if (tag === null || objects.length !== 1 || objects[0]!.text !== name)
      throw new StorageError('notStorage')
    // The service has tags, and the CORS rule of the bucket hides them from a website.
    if (!tag && textIn(objects[0]!, 'ETag'))
      throw new StorageError('notStorage')
    let conditions = isNewTaken
      && Boolean(tag)
      && await isRefused({ 'if-match': '"00000000000000000000000000000000"' })
      && await isRefused({ 'if-none-match': '*' })
    if (conditions) {
      // The right one must work too.
      try {
        await bucket.put(name, second, { 'if-match': tag })
        conditions = await isThere(second) !== null
      }
      catch (error) {
        if (!(error instanceof StorageError) || error.code !== 'conflict')
          throw error
        conditions = false
      }
    }
    await bucket.delete(name)
    if (await bucket.get(name))
      throw new StorageError('notStorage')
    return { conditions }
  }
  catch (error) {
    await bucket.delete(name).catch(() => {})
    throw error
  }
}
