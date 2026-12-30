import type { IncomingHttpHeaders } from 'node:http'
import type { S3Settings } from './s3'
import { Buffer } from 'node:buffer'
import { fail, FakeS3, xml } from '@local/sync-lab/fake-s3'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { bucketAddress, s3Storage, s3Vaults, testS3, wrongSetting } from './s3'
import { MAX_FILE, StorageError } from './storage'

const VAULT = '000102030405060708090a0b0c0d0e0f'
const [A, B] = ['a1a2a3a4a5a6a7a8', 'b1b2b3b4b5b6b7b8'] as const
const PREFIX = `my/folder/${VAULT}/`
const nameOf = (device: string) => `${PREFIX}devices/${device}.y3p`
const bytes = (text: string) => new TextEncoder().encode(text)

let fake: FakeS3
let settings: S3Settings
beforeEach(async () => {
  fake = await FakeS3.start()
  settings = {
    address: fake.address,
    region: 'garage',
    bucket: 'vaults',
    folder: 'my/folder',
    keyId: 'key',
    secret: 'word',
    pathStyle: true,
  }
})
afterEach(() => fake.stop())

const storage = (conditions = true) => s3Storage(settings, VAULT, conditions)
async function codeOf(run: Promise<unknown>): Promise<string> {
  const error = await run.then(() => new Error('worked'), error => error as Error)
  // No text of the storage.
  expect(error).toBeInstanceOf(StorageError)
  expect(`${error.stack}`).not.toContain('secret words')
  return error.message
}

it('writes, reads, lists and deletes files', async () => {
  const s3 = storage()
  expect(await s3.get(A)).toBe(null)
  await s3.put(A, bytes('one'), 'none')
  const first = (await s3.get(A))!
  expect(first.bytes).toEqual(bytes('one'))
  await s3.put(A, bytes('two!'), { tag: first.tag })
  await s3.put(B, bytes('b'), 'any')
  expect([
    ...fake.objects.keys(),
  ]).toEqual([
    nameOf(A),
    nameOf(B),
  ])

  fake.objects.set(`${PREFIX}objects/1`, Buffer.from('later'))
  fake.objects.set(`${PREFIX}devices/notes.txt`, Buffer.from('later'))
  fake.objects.set(`my/folder/${VAULT}2/devices/${A}.y3p`, Buffer.from('another vault'))
  const list = await s3.list()
  expect(list).toMatchObject({
    files: [
      { device: A, size: 4 },
      { device: B, size: 1 },
    ],
  })
  expect(await s3.unknown()).toBe(2)
  expect(list.files[0]!.tag).toBe((await s3.get(A))!.tag)
  expect(Math.abs(list.timeMs! - Date.now())).toBeLessThan(5000)

  await s3.delete(A, '')
  await s3.delete(A, '')
  expect(fake.objects.has(nameOf(A))).toBe(false)
})

it('does not replace what another device wrote, if the service helps', async () => {
  await storage().put(A, bytes('one'), 'none')
  expect(await codeOf(storage().put(A, bytes('two'), 'none'))).toBe('conflict')
  expect(await codeOf(storage().put(A, bytes('two'), { tag: '"old"' }))).toBe('conflict')
  await storage(false).put(A, bytes('two'), 'none')
  expect(fake.requests.at(-1)!.headers['if-none-match']).toBe(undefined)
})

it('reads a long list page by page', async () => {
  fake.page = 3
  const devices = Array.from({ length: 10 }, (_, number) => `${number}`.padStart(16, '0'))
  for (const device of devices)
    fake.objects.set(nameOf(device), Buffer.from('x'))
  expect((await storage().list()).files.map(({ device }) => device)).toEqual(devices)
})

it('gives an error and never a shorter list', async () => {
  fake.objects.set(nameOf(A), Buffer.from('x'))
  const row = (key: string, more = '') => `<Contents><Key>${key}</Key><Size>1</Size>${more}</Contents>`
  const listOf = (inside: string) => `<ListBucketResult>${inside}</ListBucketResult>`
  for (const text of [
    listOf('<IsTruncated>true</IsTruncated>'),
    // The same page for ever
    listOf(`<IsTruncated>true</IsTruncated><NextContinuationToken>1</NextContinuationToken>`),
    // Cut off, whatever it says
    ...['True', '1', ' true ', 'false', ''].map(word => listOf(`<IsTruncated>${word}</IsTruncated><NextContinuationToken>1</NextContinuationToken>`)),
    listOf('<NextContinuationToken>1</NextContinuationToken>'),
    listOf('<IsTruncated>yes</IsTruncated>'),
    listOf(row(nameOf(A)) + row(nameOf(A))),
    listOf(row(nameOf(A), '<Size>2</Size>')),
    listOf(`<Contents><Key>${nameOf(A)}</Key></Contents>`),
    listOf('<Contents><Size>1</Size></Contents>'),
    listOf(`<EncodingType>url</EncodingType>${row('%zz')}`),
    listOf(Array.from({ length: 1001 }, (_, number) => row(`${number}`)).join('')),
    `<ListBucketResult>${row(nameOf(A))}`,
    '<html><body>Welcome</body></html>',
    '',
    listOf(' '.repeat(1024 * 1024)),
  ]) {
    fake.lie = ({ name }, response) => {
      if (!name)
        xml(response, 200, text)
      return !name
    }
    expect(await codeOf(storage().list()), text.slice(0, 100)).toBe('notStorage')
  }
})

it('ends a list that has always one more page', async () => {
  let page = 0
  fake.lie = (_, response) => {
    xml(response, 200, `<ListBucketResult><IsTruncated>true</IsTruncated><NextContinuationToken>${page++}</NextContinuationToken></ListBucketResult>`)
    return true
  }
  expect(await codeOf(storage().list())).toBe('notStorage')
  expect(page).toBe(100)
})

it('takes no name from a list that it would not make itself', async () => {
  for (const name of [`../${A}.y3p`, `${PREFIX}devices/${A.toUpperCase()}.y3p`, `other/${VAULT}/devices/${A}.y3p`])
    fake.objects.set(name, Buffer.from('x'))
  fake.lie = ({ name, query }, response) => {
    if (!name) {
      const rows = [
        ...fake.objects.keys(),
      ].map(key => `<Contents><Key>${key}</Key><Size>1</Size></Contents>`)
      xml(response, 200, `<ListBucketResult><Prefix>${query.get('prefix')}</Prefix>${rows.join('')}</ListBucketResult>`)
    }
    return !name
  }
  expect(await storage().list()).toMatchObject({ files: [] })
  expect(await storage().unknown()).toBe(3)
})

it('says what is wrong in our own words', async () => {
  for (const [status, code, problem] of [
    [403, 'InvalidAccessKeyId', 'refused'],
    [403, 'SignatureDoesNotMatch', 'refused'],
    [401, 'Other', 'refused'],
    [403, 'RequestTimeTooSkewed', 'clock'],
    [404, 'NoSuchBucket', 'gone'],
    [404, 'NoSuchUpload', 'notStorage'],
    [403, 'QuotaExceeded', 'full'],
    [507, 'Other', 'full'],
    [400, 'AuthorizationHeaderMalformed', 'region'],
    [400, 'RequestTimeout', 'busy'],
    [409, 'ConditionalRequestConflict', 'conflict'],
    [412, 'PreconditionFailed', 'conflict'],
    [400, 'EntityTooLarge', 'tooLarge'],
    [503, 'SlowDown', 'busy'],
    [500, 'InternalError', 'busy'],
    [400, 'Whatever', 'notStorage'],
  ] as const) {
    fake.lie = (_, response) => {
      fail(response, status, code)
      return true
    }
    const s3 = storage()
    for (const run of [
      s3.list,
      () => s3.get(A),
      () => s3.put(A, bytes('x'), 'any'),
      () => s3.delete(A, ''),
    ])
      expect(await codeOf(run()), `${status} ${code}`).toBe(problem)
  }
})

it('finds out that the clock is wrong', async () => {
  for (const [minutes, problem] of [
    [-20, 'clock'],
    [20, 'clock'],
    [5, 'refused'],
  ] as const) {
    fake.lie = (_, response) => {
      response.setHeader('date', new Date(Date.now() + minutes * 60_000).toUTCString())
      fail(response, 403, 'AccessDenied')
      return true
    }
    expect(await codeOf(storage().list()), `${minutes}`).toBe(problem)
  }
})

it('reads again if the file that it replaces is gone', async () => {
  expect(await codeOf(storage().put(A, bytes('x'), { tag: '"1"' }))).toBe('conflict')
})

it('takes a missing bucket or a website for no missing file', async () => {
  fake.lie = (_, response) => {
    response.writeHead(404, { 'content-type': 'text/html' }).end('<html><body>Not found</body></html>')
    return true
  }
  expect(await codeOf(storage().get(A))).toBe('notStorage')
  // A 404 to `HEAD` or behind some proxies has no words.
  fake.lie = (_, response) => {
    response.writeHead(404).end()
    return true
  }
  expect(await storage().get(A)).toBe(null)
})

it('follows nobody to another place, and stops reading', async () => {
  fake.lie = (_, response) => {
    response.writeHead(307, { location: `${fake.address}/vaults/other` }).end()
    return true
  }
  expect(await codeOf(storage().get(A))).toBe('notStorage')
  expect(await codeOf(storage().put(A, bytes('x'), 'any'))).toBe('notStorage')
  expect(fake.requests).toHaveLength(2)

  let sent = 0
  fake.lie = async (_, response) => {
    response.writeHead(200)
    while (!response.destroyed && sent < 100) {
      sent++
      await new Promise(resolve => response.write(new Uint8Array(1024 * 1024), resolve))
    }
    return true
  }
  expect((await storage().get(A))!.bytes).toHaveLength(MAX_FILE + 1)
  expect(sent).toBeLessThan(50)
  expect(await codeOf(storage().put(A, new Uint8Array(MAX_FILE + 1), 'any'))).toBe('tooLarge')
})

it('says offline if nobody answers, or the answer is cut off', async () => {
  fake.lie = (_, response) => {
    response.writeHead(200, { 'content-length': '10' }).write('half', () => response.destroy())
    return true
  }
  expect(await codeOf(storage().get(A))).toBe('offline')
  await fake.stop()
  expect(await codeOf(storage().list())).toBe('offline')
})

it('finds the vaults in a folder', async () => {
  const other = '10'.repeat(16)
  for (const name of [
    nameOf(A),
    nameOf(B),
    `my/folder/${other}/devices/${A}.y3p`,
    'my/folder/notes/1',
    'my/folder/a',
    `elsewhere/${other}/a`,
  ])
    fake.objects.set(name, Buffer.from('x'))
  expect(await s3Vaults(settings)).toEqual({
    vaults: [VAULT, other],
    isWhole: true,
  })
  for (let number = 0; number < 25; number++)
    fake.objects.set(`my/folder/${`${number}`.padStart(32, 'c')}/a`, Buffer.from('x'))
  const { vaults, isWhole } = await s3Vaults(settings)
  expect([vaults.length, isWhole]).toEqual([20, false])
})

it('tests a service before it is used', async () => {
  expect(await testS3(settings, VAULT)).toEqual({ conditions: true })
  expect(fake.objects.size).toBe(0)
  fake.conditions = false
  expect(await testS3(settings, VAULT)).toEqual({ conditions: false })
  expect(fake.objects.size).toBe(0)

  // It says that it refused, and wrote all the same.
  fake.lie = ({ method, name, headers, body }, response) => {
    const isWrong = method === 'PUT' && Boolean(headers['if-match'] || headers['if-none-match'])
    if (isWrong) {
      fake.objects.set(name, body)
      fail(response, 412, 'PreconditionFailed')
    }
    return isWrong
  }
  expect(await testS3(settings, VAULT)).toEqual({ conditions: false })

  // The same only for the wrong tag, then the right one is refused, or taken and not written, and then a new file is refused.
  const NO_TAG = '"00000000000000000000000000000000"'
  const lies: [(headers: IncomingHttpHeaders) => boolean, (name: string, body: Buffer) => void, boolean][] = [
    [
      headers => headers['if-match'] === NO_TAG,
      (name, body) => fake.objects.set(name, body),
      false,
    ],
    [
      headers => Boolean(headers['if-match']) && headers['if-match'] !== NO_TAG,
      () => {},
      false,
    ],
    [
      headers => Boolean(headers['if-match']) && headers['if-match'] !== NO_TAG,
      () => {},
      true,
    ],
    [
      headers => Boolean(headers['if-none-match']),
      () => {},
      false,
    ],
  ]
  for (const [isIt, change, isTaken] of lies) {
    fake.lie = ({ method, name, headers, body }, response) => {
      const lies = method === 'PUT' && isIt(headers)
      if (lies) {
        change(name, body)
        if (isTaken)
          response.writeHead(200).end()
        else
          fail(response, 412, 'PreconditionFailed')
      }
      return lies
    }
    expect(await testS3(settings, VAULT)).toEqual({ conditions: false })
    expect(fake.objects.size).toBe(0)
  }

  for (const [method, answer] of [
    ['GET', 'nothing'],
    ['PUT', ''],
    ['DELETE', ''],
  ]) {
    fake.lie = (request, response) => {
      const isIt = request.method === method && Boolean(request.name)
      if (isIt)
        response.writeHead(200).end(answer)
      return isIt
    }
    expect(await codeOf(testS3(settings, VAULT)), method).toBe('notStorage')
  }
}, 30_000)

it('refuses a bucket whose CORS rule hides the tags', async () => {
  fake.lie = ({ method, name }, response) => {
    const held = method === 'GET' && name
      ? fake.objects.get(name)
      : undefined
    if (held)
      response.writeHead(200).end(held)
    return Boolean(held)
  }
  expect(await codeOf(testS3(settings, VAULT))).toBe('notStorage')
  expect(fake.objects.size).toBe(0)
  // A service without any tags is only one without conditions.
  fake.tags = false
  expect(await testS3(settings, VAULT)).toEqual({ conditions: false })
})

it('says which setting is wrong', () => {
  expect(wrongSetting(settings)).toBe(null)
  for (const [key, values] of Object.entries({
    address: ['http://example.org', ''],
    region: ['', 'a/b', 'a b'],
    bucket: [
      '',
      'ab',
      'Upper',
      '-ab',
      'a..b',
      'a/b',
      'x'.repeat(64),
    ],
    folder: ['/a', '..'],
    keyId: ['', 'a b', 'a/b', 'a\nb'],
    secret: ['', 'a\r\nb', 'é'],
  })) {
    for (const value of values)
      expect(wrongSetting({ ...settings, [key]: value }), `${key} ${value}`).toBe(key)
  }
  expect(wrongSetting({ ...settings, bucket: 'my.vaults' })).toBe(null)
  expect(wrongSetting({ ...settings, bucket: 'my.vaults', pathStyle: false })).toBe('bucket')
  for (const address of ['https://192.168.1.2', 'http://127.0.0.1:3900', 'http://localhost:3900'])
    expect(wrongSetting({ ...settings, address, pathStyle: false }), address).toBe('pathStyle')
  expect(bucketAddress({ ...settings, address: 'https://s3.example:9000/x/', pathStyle: false })).toBe('https://vaults.s3.example:9000/x')
  expect(bucketAddress({ ...settings, address: 'https://s3.example/' })).toBe('https://s3.example/vaults')
})
