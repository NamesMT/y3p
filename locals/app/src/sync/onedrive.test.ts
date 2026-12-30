import type { FakeItem, FakeOneDriveRequest } from '@local/sync-lab/fake-onedrive'
import { json } from '@local/sync-lab/fake-drive'
import { failOneDrive, FakeOneDrive, FILES } from '@local/sync-lab/fake-onedrive'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { sendPut } from './http'
import { GRAPH, isOwnFile } from './names'
import { newOneDriveFolder, oneDriveStorage, oneDriveVaults } from './onedrive'
import { MAX_FILE, StorageError } from './storage'

const VAULT = '000102030405060708090a0b0c0d0e0f'
const [A, B] = ['a1a2a3a4a5a6a7a8', 'b1b2b3b4b5b6b7b8'] as const
const bytes = (text: string) => new TextEncoder().encode(text)

let fake: FakeOneDrive
let folder: FakeItem
const login = vi.fn(async (_ended: string | null) => 'token-1')
beforeEach(async () => {
  fake = await FakeOneDrive.start()
  folder = fake.add({ name: VAULT })
  vi.stubGlobal('fetch', vi.fn(fake.fetch))
  login.mockClear()
})
afterEach(async () => {
  vi.unstubAllGlobals()
  await fake.stop()
})

const storage = () => oneDriveStorage(VAULT, login)
async function codeOf(run: Promise<unknown>): Promise<string> {
  const error = await run.then(() => new Error('worked'), error => error as Error)
  expect(error).toBeInstanceOf(StorageError)
  // No text and no address of Microsoft.
  expect(`${error.stack}`).not.toMatch(/secret words|in-the-address/)
  return error.message
}
function inFolder() {
  return [
    ...fake.items.values(),
  ].filter(({ parent }) => parent === folder.id)
}
const stored = (device: string) => fake.at(`${VAULT}/${device}.y3p`)?.bytes?.toString()
const isWrite = ({ method }: FakeOneDriveRequest) => method === 'PUT'
const isList = ({ path }: FakeOneDriveRequest) => path.endsWith('/children')
/** Changes what is said about a file. */
function sayOf(change: Record<string, unknown>) {
  fake.lie = ({ method, path }, response) => {
    if (method !== 'GET' || !path.endsWith('.y3p'))
      return false
    json(response, {
      ...fake.shown(fake.at(`${VAULT}/${A}.y3p`)!),
      ...change,
    })
    return true
  }
}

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
    parent: folder,
    bytes: bytes('mine'),
  })
  fake.add({ name: 'more', parent: folder })

  const { files } = await drive.list()
  const second = (await drive.get(A))!
  expect(second.bytes).toEqual(bytes('two!'))
  expect(files.map(({ device, size, tag }) => ({ device, size, tag }))).toEqual([
    { device: A, size: 4, tag: second.tag },
    { device: B, size: 1, tag: (await drive.get(B))!.tag },
  ])
  expect(files[0]!.savedMs).toBeGreaterThan(0)
  expect(await drive.unknown()).toBe(2)

  expect(await codeOf(drive.delete(A, first.tag))).toBe('conflict')
  await drive.delete(A, second.tag)
  await drive.delete(A, second.tag)
  expect(await drive.get(A)).toBe(null)
  expect((await drive.list()).files.map(({ device }) => device)).toEqual([B])
})

it('keeps every byte of a file', async () => {
  const all = new Uint8Array(70_000).map((_, at) => at * 7)
  await storage().put(A, all, 'none')
  expect((await storage().get(A))!.bytes).toEqual(all)
  await storage().put(A, new Uint8Array(MAX_FILE), 'any')
  expect((await storage().get(A))!.bytes).toHaveLength(MAX_FILE)
  expect(await codeOf(storage().put(A, new Uint8Array(MAX_FILE + 1), 'any'))).toBe('tooLarge')
})

it('stops a download after one byte too many', async () => {
  fake.add({
    name: `${A}.y3p`,
    parent: folder,
    bytes: new Uint8Array(MAX_FILE + 100),
  })
  expect((await storage().get(A))!.bytes).toHaveLength(MAX_FILE + 1)
})

it('never makes a folder again that is gone', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  const { tag } = (await drive.get(A))!
  const put = (await drive.preparePut(A, bytes('two'), { tag }))!
  fake.delete(folder)
  for (const run of [
    () => drive.list(),
    () => drive.get(A),
    () => drive.put(A, bytes('two'), 'any'),
    () => drive.put(A, bytes('two'), 'none'),
    () => drive.put(A, bytes('two'), { tag }),
    () => drive.delete(A, tag),
  ])
    expect(await codeOf(run())).toBe('gone')
  expect((await sendPut(put, bytes('two'))).status).toBe(412)
  expect(fake.items.size).toBe(1)

  // A file in its place
  fake.add({
    name: VAULT,
    bytes: bytes('no folder'),
  })
  expect(await codeOf(drive.get(A))).toBe('gone')
})

it.each(['new', 'changed'])('does not make a folder again that goes just before a write: %s file', async (kind) => {
  const drive = storage()
  if (kind === 'changed')
    await drive.put(A, bytes('one'), 'none')
  fake.lie = (request) => {
    if (isWrite(request))
      fake.delete(folder)
    return false
  }
  expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('conflict')
  expect(fake.items.size).toBe(1)
})

it('refuses to write over another file than expected', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  const { tag } = (await drive.get(A))!
  expect(await codeOf(drive.put(A, bytes('two'), 'none'))).toBe('conflict')
  await drive.put(A, bytes('two'), { tag })
  expect(await codeOf(drive.put(A, bytes('three'), { tag }))).toBe('conflict')
  expect(await codeOf(drive.put(B, bytes('b'), { tag }))).toBe('conflict')
  expect(stored(A)).toBe('two')

  // Another one is faster, after this one has looked.
  fake.lie = (request) => {
    if (isWrite(request))
      fake.at(`${VAULT}/${A}.y3p`)!.version++
    return false
  }
  expect(await codeOf(drive.put(A, bytes('three'), 'any'))).toBe('conflict')
  expect(stored(A)).toBe('two')
  fake.lie = (request) => {
    if (isWrite(request)) {
      fake.add({
        name: `${B}.y3p`,
        parent: folder,
        bytes: bytes('faster'),
      })
    }
    return false
  }
  expect(await codeOf(drive.put(B, bytes('b'), 'none'))).toBe('conflict')
  expect(stored(B)).toBe('faster')
})

it('notices a write that was not kept', async () => {
  const drive = storage()
  fake.isKeeping = false
  expect(await codeOf(drive.put(A, bytes('one'), 'none'))).toBe('conflict')
  fake.isKeeping = true
  await drive.put(A, bytes('one'), 'none')
  fake.isKeeping = false
  // Also with the same size.
  expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('conflict')
  fake.isKeeping = true
  fake.lie = (request) => {
    if (isWrite(request))
      request.body.fill(0)
    return false
  }
  expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('conflict')
  for (const wrong of [
    { name: `${A}.y3p`, size: 4 },
    { name: `${A} 1.y3p`, size: 3 },
  ]) {
    fake.lie = (request, response) => {
      if (!isWrite(request))
        return false
      json(response, wrong)
      return true
    }
    expect(await codeOf(drive.put(A, bytes('two'), 'any'))).toBe('conflict')
  }
})

it('prepares an upload only for a file that is there already', async () => {
  const drive = storage()
  expect(await drive.preparePut(A, bytes('one'), 'any')).toBe(null)
  await drive.put(A, bytes('one'), 'none')
  const { tag } = (await drive.get(A))!
  expect(await drive.preparePut(A, bytes('two'), 'none')).toBe(null)
  expect(await codeOf(drive.preparePut(A, bytes('two'), { tag: 'other' }))).toBe('conflict')
  const put = (await drive.preparePut(A, bytes('two'), { tag }))!
  expect(put).toEqual({
    url: `${GRAPH}/v1.0/me/drive/special/approot:/${VAULT}/${A}.y3p:/content`,
    headers: { 'authorization': 'Bearer token-1', 'content-type': 'application/octet-stream', 'if-match': tag },
  })
  // The background worker of the extension sends nothing to any other address.
  expect(isOwnFile(put.url, { type: 'oneDrive', address: GRAPH }, VAULT, A)).toBe(true)
  expect((await sendPut(put, bytes('two'))).status).toBe(200)
  expect(stored(A)).toBe('two')
  expect((await sendPut(put, bytes('three'))).status).toBe(412)
  expect(stored(A)).toBe('two')
})

it('sends the login only to Microsoft Graph', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  await drive.get(A)
  await drive.list()
  const downloads = fake.requests.filter(({ host }) => host === FILES)
  expect(downloads).toHaveLength(2)
  for (const { headers } of downloads) {
    expect(headers).not.toHaveProperty('authorization')
    expect(headers).not.toHaveProperty('cookie')
  }
  for (const [url, init] of vi.mocked(fetch).mock.calls) {
    expect(init).toMatchObject({ redirect: 'manual', credentials: 'omit', referrerPolicy: 'no-referrer' })
    expect(new Headers(init!.headers).has('authorization')).toBe(String(url).startsWith(`${GRAPH}/`))
  }
})

it('follows no redirect, and takes no address that is not https', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  fake.lie = ({ host }, response) => {
    if (host !== FILES)
      return false
    response.writeHead(302, { location: 'https://elsewhere.example/' }).end()
    return true
  }
  expect(await codeOf(drive.get(A))).toBe('notStorage')
  for (const given of [
    'http://files.onedrive.example/x',
    'https://me:word@files.onedrive.example/x',
    'data:,one',
    '//files.onedrive.example/x',
    7,
  ]) {
    fake.requests.length = 0
    sayOf({ '@microsoft.graph.downloadUrl': given })
    expect(await codeOf(drive.get(A)), String(given)).toBe('notStorage')
    expect(fake.requests.every(({ host }) => host === new URL(GRAPH).host)).toBe(true)
  }
  expect(fake.requests.some(({ host }) => host === 'elsewhere.example')).toBe(false)
})

it('reads from Graph itself once Microsoft has ended the other addresses', async () => {
  fake.downloads = 'ended'
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  expect((await drive.get(A))!.bytes).toEqual(bytes('one'))
  sayOf({ '@microsoft.graph.downloadUrl': undefined })
  expect((await drive.get(A))!.bytes).toEqual(bytes('one'))
})

it('says what went wrong with a download', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  for (const [status, code] of [
    [503, 'busy'],
    [429, 'busy'],
    [403, 'notStorage'],
  ] as const) {
    fake.lie = ({ host }, response) => {
      if (host !== FILES)
        return false
      response.writeHead(status).end()
      return true
    }
    expect(await codeOf(drive.get(A)), String(status)).toBe(code)
  }
})

it('takes a file only with the size that it should have', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  sayOf({ size: 5 })
  expect(await codeOf(drive.get(A))).toBe('notStorage')
  fake.lie = ({ host }, response) => {
    if (host !== FILES)
      return false
    response.writeHead(200).end('<html>')
    return true
  }
  expect(await codeOf(drive.get(A))).toBe('notStorage')

  // Its device saves it between the two requests.
  let isFirst = true
  fake.lie = ({ host }) => {
    if (host === FILES && isFirst) {
      isFirst = false
      const file = fake.at(`${VAULT}/${A}.y3p`)!
      file.bytes = file.bytes!.subarray(0, 2)
      file.version++
    }
    return false
  }
  expect((await drive.get(A))!.bytes).toEqual(bytes('on'))
})

it('takes nothing strange for a file', async () => {
  const drive = storage()
  await drive.put(A, bytes('one'), 'none')
  for (const change of [
    { eTag: 'a\r\nx: y' },
    { eTag: '' },
    { eTag: undefined },
    { size: '3' },
    { size: -1 },
    { file: undefined },
    { name: `${A.toUpperCase()}.y3p` },
  ]) {
    sayOf(change)
    expect(await codeOf(drive.get(A)), JSON.stringify(change)).toBe('notStorage')
  }
})

it('gets a new login once', async () => {
  login.mockResolvedValueOnce('old')
  await storage().put(A, bytes('one'), 'none')
  expect(login.mock.calls).toEqual([
    [null],
    ['old'],
  ])
  expect(inFolder()).toHaveLength(1)

  fake.tokens.clear()
  login.mockClear()
  expect(await codeOf(storage().list())).toBe('refused')
  expect(login).toHaveBeenCalledTimes(2)
})

it('reads all pages, and refuses a list that is not whole', async () => {
  for (let at = 0; at < 7; at++) {
    fake.add({
      name: `${String(at).repeat(16)}.y3p`,
      parent: folder,
      bytes: bytes('x'),
    })
  }
  fake.page = 3
  expect((await storage().list()).files).toHaveLength(7)
  const list = `${GRAPH}/v1.0/me/drive/special/approot:/${VAULT}:/children`
  const file = fake.shown(inFolder()[0]!)
  for (const wrong of [
    {
      value: [file, file],
    },
    {
      value: [
        { ...file, size: null },
      ],
    },
    {
      value: [
        { size: 1 },
      ],
    },
    { value: 'none' },
    {},
    [],
    ...[
      // Always the same page
      `${list}?$skiptoken=1`,
      `${list.replace(VAULT, 'f'.repeat(32))}?$skiptoken=1`,
      `${list}/../../x`,
      list.replace(GRAPH, 'https://elsewhere.example'),
      list.replace('https', 'http'),
      list.replace('https://', 'https://me@'),
      '?$skiptoken=1',
      '',
      null,
      7,
    ].map(next => ({ 'value': [], '@odata.nextLink': next })),
  ]) {
    fake.requests.length = 0
    fake.lie = (request, response) => {
      if (!isList(request))
        return false
      json(response, wrong)
      return true
    }
    expect(await codeOf(storage().list()), JSON.stringify(wrong)).toBe('notStorage')
    expect(fake.requests.every(({ host, path }) => GRAPH.endsWith(host) && path.includes(VAULT))).toBe(true)
  }
})

it.each([200, 404])('does not take a web page with %i for an answer', async (status) => {
  const drive = storage()
  fake.lie = (_, response) => {
    response.writeHead(status, { 'content-type': 'text/html' }).end('<html>secret words</html>')
    return true
  }
  for (const run of [
    () => drive.list(),
    () => drive.get(A),
    () => drive.put(A, bytes('one'), 'none'),
  ])
    expect(await codeOf(run())).toBe('notStorage')
})

it.each([
  [507, 'quotaLimitReached', 'full'],
  [403, 'quotaLimitReached', 'full'],
  [429, 'activityLimitReached', 'busy'],
  [403, 'activityLimitReached', 'busy'],
  [423, 'notAllowed', 'busy'],
  [503, 'serviceNotAvailable', 'busy'],
  [403, 'accessDenied', 'refused'],
  [400, 'invalidRequest', 'notStorage'],
])('says what %i with %s means', async (status, reason, code) => {
  fake.lie = (request, response) => {
    if (!isWrite(request))
      return false
    failOneDrive(response, status, reason)
    return true
  }
  expect(await codeOf(storage().put(A, bytes('one'), 'none'))).toBe(code)
})

it('makes the folder of a vault once, and finds the vaults', async () => {
  const other = 'f'.repeat(32)
  await newOneDriveFolder(login, other)
  await newOneDriveFolder(login, other)
  await newOneDriveFolder(login, VAULT)
  expect(fake.items.size).toBe(3)
  fake.add({ name: 'notes' })
  fake.add({
    name: 'e'.repeat(32),
    bytes: bytes('a file'),
  })
  expect(await oneDriveVaults(login)).toEqual([VAULT, other])
  expect(await codeOf(newOneDriveFolder(login, 'e'.repeat(32)))).toBe('gone')
})
