import type { FakeDriveRequest } from '@local/sync-lab/fake-drive'
import { failDrive, FakeDrive, json } from '@local/sync-lab/fake-drive'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { driveStorage, driveVaults, newDriveFolder } from './drive'
import { GOOGLE, isOwnFile } from './names'
import { MAX_FILE, StorageError } from './storage'

const VAULT = '000102030405060708090a0b0c0d0e0f'
const [A, B] = ['a1a2a3a4a5a6a7a8', 'b1b2b3b4b5b6b7b8'] as const
const bytes = (text: string) => new TextEncoder().encode(text)

let fake: FakeDrive
let folderId: string
const login = vi.fn(async (_ended: string | null) => 'token-1')
beforeEach(async () => {
  fake = await FakeDrive.start()
  folderId = fake.add({ name: VAULT, parent: fake.add({ name: 'y3p' }).id }).id
  vi.stubGlobal('fetch', fake.fetch)
  login.mockClear()
})
afterEach(async () => {
  vi.unstubAllGlobals()
  await fake.stop()
})

const storage = (id = folderId, accountId = '1234') => driveStorage({ accountId, accountName: '', folderId: id }, login)
async function codeOf(run: Promise<unknown>): Promise<string> {
  const error = await run.then(() => new Error('worked'), error => error as Error)
  expect(error).toBeInstanceOf(StorageError)
  // No text of Drive.
  expect(`${error.stack}`).not.toContain('secret words')
  return error.message
}
function inFolder() {
  return [
    ...fake.files.values(),
  ].filter(({ parent }) => parent === folderId)
}
const writes = () => fake.requests.filter(({ method }) => method !== 'GET')
const isWrite = ({ method }: FakeDriveRequest) => method === 'PATCH' || method === 'POST'

it('writes, reads, lists and deletes files', async () => {
  const drive = storage()
  expect(await drive.get(A)).toBe(null)
  await drive.put(A, bytes('one'), 'none')
  const first = (await drive.get(A))!
  expect(first.bytes).toEqual(bytes('one'))
  await drive.put(A, bytes('two!'), { tag: first.tag })
  await drive.put(B, bytes('b'), 'any')
  fake.add({
    name: 'notes.txt',
    parent: folderId,
    bytes: bytes('mine'),
  })
  fake.add({
    name: `${A}.y3p`,
    bytes: bytes('elsewhere'),
  })

  const { files } = await drive.list()
  const second = (await drive.get(A))!
  expect(second.bytes).toEqual(bytes('two!'))
  expect(files.map(({ device, size, tag }) => ({ device, size, tag }))).toEqual([
    { device: A, size: 4, tag: second.tag },
    { device: B, size: 1, tag: (await drive.get(B))!.tag },
  ])
  expect(await drive.unknown()).toBe(1)
  expect(inFolder()).toHaveLength(3)

  await drive.delete(A, second.tag)
  await drive.delete(A, second.tag)
  expect(await drive.get(A)).toBe(null)
  expect((await drive.list()).files.map(({ device }) => device)).toEqual([B])
})

it('keeps every byte of a file', async () => {
  const all = new Uint8Array(70_000).map((_, at) => at * 7)
  await storage().put(A, all, 'none')
  expect((await storage().get(A))!.bytes).toEqual(all)
  const most = new Uint8Array(MAX_FILE)
  await storage().put(A, most, 'any')
  expect((await storage().get(A))!.bytes).toHaveLength(MAX_FILE)
  expect(await codeOf(storage().put(A, new Uint8Array(MAX_FILE + 1), 'any'))).toBe('tooLarge')
})

it('stops a download after one byte too many', async () => {
  fake.add({
    name: `${A}.y3p`,
    parent: folderId,
    bytes: new Uint8Array(MAX_FILE + 100),
  })
  expect((await storage().get(A))!.bytes).toHaveLength(MAX_FILE + 1)
})

it('never takes a folder that is gone for an empty one', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  fake.files.get(folderId)!.trashed = true
  expect(await codeOf(drive.list())).toBe('gone')
  expect(await codeOf(drive.get(A))).toBe('gone')
  expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('gone')

  fake.files.get(folderId)!.trashed = false
  // The folder above it.
  fake.files.get(fake.files.get(folderId)!.parent)!.trashed = true
  expect(await codeOf(drive.list())).toBe('gone')

  const before = fake.files.size
  fake.delete(folderId)
  expect(await codeOf(drive.list())).toBe('gone')
  expect(await codeOf(drive.get(A))).toBe('gone')
  expect(await codeOf(drive.delete(A, ''))).toBe('gone')
  expect(await codeOf(drive.put(A, bytes('two'), 'none'))).toBe('gone')
  expect(fake.files.size).toBeLessThan(before)
})

it('does not take a file in the place of the folder', async () => {
  const file = fake.add({
    name: VAULT,
    bytes: bytes('no folder'),
  })
  expect(await codeOf(storage(file.id).list())).toBe('gone')
})

it('notices a write that ended in the trash', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  // After it was found, and before it is written.
  fake.lie = (request) => {
    if (isWrite(request))
      inFolder()[0]!.trashed = true
    return false
  }
  expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('conflict')
  fake.lie = () => false
  expect(await drive.get(A)).toBe(null)
  await drive.put(A, bytes('two'), 'none')
  expect((await drive.get(A))!.bytes).toEqual(bytes('two'))
})

it('notices a write that was not kept, or whose file went', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  fake.lie = (request) => {
    if (isWrite(request))
      request.body.fill(0)
    return false
  }
  expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('conflict')
  fake.lie = (request) => {
    if (isWrite(request))
      fake.delete(inFolder()[0]!.id)
    return false
  }
  expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('conflict')
})

it('refuses to write over another file than expected', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  const { tag } = (await drive.get(A))!
  expect(await codeOf(drive.put(A, bytes('two'), 'none'))).toBe('conflict')
  await drive.put(A, bytes('two'), { tag })
  expect(await codeOf(drive.put(A, bytes('three'), { tag }))).toBe('conflict')
  expect((await drive.get(A))!.bytes).toEqual(bytes('two'))
  expect(await codeOf(drive.put(B, bytes('b'), { tag }))).toBe('conflict')
})

it('prepares an upload only for the one file that is there already', async () => {
  const drive = storage()
  expect(await drive.preparePut(A, bytes('one'), 'any')).toBe(null)
  await drive.put(A, bytes('one'), 'none')
  const { tag } = (await drive.get(A))!
  expect(await drive.preparePut(A, bytes('two'), 'none')).toBe(null)
  expect(await codeOf(drive.preparePut(A, bytes('two'), { tag: 'other' }))).toBe('conflict')
  const [file] = inFolder()
  const put = (await drive.preparePut(A, bytes('two'), { tag }))!
  expect(put).toEqual({
    method: 'PATCH',
    url: `${GOOGLE}/upload/drive/v3/files/${file!.id}?uploadType=media`,
    headers: { 'authorization': 'Bearer token-1', 'content-type': 'application/octet-stream' },
  })
  // The background worker of the extension sends nothing to any other address.
  expect(isOwnFile(put.url, { type: 'googleDrive', address: GOOGLE }, VAULT, A)).toBe(true)
  fake.add({
    name: `${A}.y3p`,
    parent: folderId,
    bytes: bytes('second'),
  })
  expect(await drive.preparePut(A, bytes('two'), 'any')).toBe(null)
})

it('takes the older of two files, and tidies up with the next write', async () => {
  const newer = fake.add({
    name: `${A}.y3p`,
    parent: folderId,
    bytes: bytes('newer'),
    createdMs: 2000,
  })
  const old = fake.add({
    name: `${A}.y3p`,
    parent: folderId,
    bytes: bytes('older'),
    createdMs: 1000,
  })
  const drive = storage()
  const { files } = await drive.list()
  expect(files).toHaveLength(1)
  expect(await drive.unknown()).toBe(0)
  expect((await drive.get(A))!).toEqual({
    bytes: bytes('older'),
    tag: files[0]!.tag,
  })
  // Reading deletes nothing.
  expect(fake.files.has(newer.id)).toBe(true)
  await drive.put(A, bytes('next'), { tag: files[0]!.tag })
  expect(inFolder().filter(({ trashed }) => !trashed).map(({ id }) => id)).toEqual([old.id])
})

it('touches nothing in another account', async () => {
  const drive = storage(folderId, '5678')
  for (const run of [
    () => drive.list(),
    () => drive.get(A),
    () => drive.put(A, bytes('one'), 'any'),
    () => drive.delete(A, ''),
  ]) {
    expect(await codeOf(run())).toBe('account')
  }
  expect(writes()).toEqual([])
  expect(fake.requests.every(({ path }) => path === '/drive/v3/about')).toBe(true)
})

it('gets a new login once', async () => {
  login.mockResolvedValueOnce('old')
  await storage().put(A, bytes('one'), 'none')
  expect(login.mock.calls).toEqual([
    [null],
    ['old'],
  ])
  expect(fake.files.size).toBe(3)

  fake.tokens.clear()
  login.mockClear()
  expect(await codeOf(storage().list())).toBe('refused')
  expect(login).toHaveBeenCalledTimes(2)
})

it('reads all pages, and refuses a list that is not whole', async () => {
  for (let at = 0; at < 7; at++) {
    fake.add({
      name: `${String(at).repeat(16)}.y3p`,
      parent: folderId,
      bytes: bytes('x'),
    })
  }
  fake.page = 3
  expect((await storage().list()).files).toHaveLength(7)
  for (const wrong of [
    { files: [], incompleteSearch: true },
    { files: [], nextPageToken: 'same' },
    { files: 'none' },
    {
      files: [
        { id: 'a/b', name: 'x' },
      ],
    },
    {
      files: [
        { id: 'a' },
      ],
    },
    {},
    [],
  ]) {
    fake.lie = ({ path, query }, response) => {
      if (path !== '/drive/v3/files' || !query.has('q'))
        return false
      json(response, wrong)
      return true
    }
    expect(await codeOf(storage().list()), JSON.stringify(wrong)).toBe('notStorage')
  }
})

it.each([
  [403, 'storageQuotaExceeded', 'full'],
  [403, 'userRateLimitExceeded', 'busy'],
  [403, 'rateLimitExceeded', 'busy'],
  [403, 'insufficientPermissions', 'refused'],
  [429, 'rateLimitExceeded', 'busy'],
  [500, 'internalError', 'busy'],
  [400, 'badRequest', 'notStorage'],
])('says what %i with %s means', async (status, reason, code) => {
  fake.lie = (request, response) => {
    if (!isWrite(request))
      return false
    failDrive(response, status, reason)
    return true
  }
  expect(await codeOf(storage().put(A, bytes('one'), 'none'))).toBe(code)
})

it('makes the folders once', async () => {
  const other = 'f'.repeat(32)
  const made = await newDriveFolder(login, other)
  expect(made).toMatchObject({ accountId: '1234', accountName: 'ana@mail.example' })
  expect(await newDriveFolder(login, other)).toEqual(made)
  expect((await newDriveFolder(login, VAULT)).folderId).toBe(folderId)
  expect([
    ...fake.files.values(),
  ].filter(({ name }) => name === 'y3p')).toHaveLength(1)

  // The user has moved and renamed things: it is still the same folder.
  fake.files.get(folderId)!.parent = 'root'
  for (const file of fake.files.values()) {
    if (file.name === 'y3p')
      file.name = 'My passwords'
  }
  expect((await newDriveFolder(login, VAULT)).folderId).toBe(folderId)

  expect(await driveVaults(login)).toEqual([
    { vault: VAULT, folderId },
    { vault: other, folderId: made.folderId },
  ])
})

it('takes the folder of another device that made one at the same moment', async () => {
  const vault = 'e'.repeat(32)
  let theirs = ''
  fake.lie = ({ method, body }) => {
    if (method === 'POST' && !theirs && body.toString().includes(vault))
      theirs = fake.add({ name: vault }).id
    return false
  }
  expect((await newDriveFolder(login, vault)).folderId).toBe(theirs)
})

it('refuses a list that has a file twice, and deletes nothing', async () => {
  await storage().put(A, bytes('one'), 'none')
  const [file] = inFolder()
  fake.lie = ({ method, path, query }, response) => {
    if (method !== 'GET' || path !== '/drive/v3/files' || !query.get('q')!.includes(A))
      return false
    const shown = { id: file!.id, name: file!.name, size: '3' }
    json(response, {
      files: [shown, shown],
    })
    return true
  }
  expect(await codeOf(storage().put(A, bytes('two'), 'any'))).toBe('notStorage')
  expect(inFolder()).toHaveLength(1)
})

it('deletes only what is expected, and into the trash', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  const { tag } = (await drive.get(A))!
  await drive.put(A, bytes('two'), 'any')
  expect(await codeOf(drive.delete(A, tag))).toBe('conflict')
  expect(inFolder()[0]!.trashed).toBe(false)
  await drive.delete(A, (await drive.get(A))!.tag)
  expect(await drive.get(A)).toBe(null)
  expect(inFolder()[0]!.trashed).toBe(true)
  expect(inFolder()[0]!.bytes.toString()).toBe('two')
})
