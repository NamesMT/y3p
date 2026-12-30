import type { IncomingHttpHeaders, Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import type { ServerStorage } from './server'
import { createHash } from 'node:crypto'
import { createServer } from 'node:http'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { findServer, join, newSecret, serverStorage } from './server'

// Our server's adapter with answers that our server would not give. `services/server.test.ts` has the real one.

const VAULT = '000102030405060708090a0b0c0d0e0f'
const [A, B] = ['a1a2a3a4a5a6a7a8', 'b1b2b3b4b5b6b7b8'] as const
const FILE = new TextEncoder().encode('a file')
const HASH = createHash('sha256').update(FILE).digest('base64url')

let server: Server
let address: string
let storage: ServerStorage
let answer: { status: number, body: unknown, headers?: Record<string, string> }
let asked: { method: string, url: string, headers: IncomingHttpHeaders }[]
beforeEach(async () => {
  asked = []
  server = createServer((request, response) => {
    asked.push({ method: request.method!, url: request.url!, headers: request.headers })
    request.resume().on('end', () => {
      response.writeHead(answer.status, answer.headers).end(typeof answer.body === 'string'
        ? answer.body
        : JSON.stringify(answer.body))
    })
  })
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  address = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
  storage = serverStorage({ address, token: 'token' }, VAULT)
})
afterEach(async () => {
  server.closeAllConnections()
  await new Promise(resolve => server.close(resolve))
})

const codeOf = (run: Promise<unknown>) => run.then(() => 'worked', error => `${error.name} ${error.code}`)
const file = {
  device: A,
  size: 6,
  time: 1,
  hash: HASH,
}
const list = {
  cursor: 'c',
  time: 5,
  devices: [],
  files: [file],
  objects: 0,
}

it('takes no answer that it does not understand', async () => {
  for (const [status, body] of [
    [200, '<html>Sign in</html>'],
    [200, '[]'],
    [
      400,
      {
        error: { toString: 1 },
      },
    ],
    [
      400,
      '['.repeat(400_000),
    ],
    [
      404,
      {
        error: ['notFound'],
      },
    ],
    [
      418,
      { error: 'notFound' },
    ],
  ] as const) {
    answer = { status, body }
    for (const run of [
      storage.list,
      ...(status === 200
        ? []
        : [
            () => storage.get(A),
          ]),
      () => storage.put(A, FILE, 'none'),
      () => storage.delete(A, HASH),
      () => findServer(address),
      () => join(address, newSecret(), {
        device: A,
        token: newSecret(),
      }, VAULT),
    ])
      expect(await codeOf(run()), `${status} ${JSON.stringify(body).slice(0, 50)}`).toBe('StorageError notStorage')
  }
})

it('takes only a whole list', async () => {
  for (const wrong of [
    {
      files: [file, file],
    },
    {
      files: [
        { ...file, device: '../x' },
      ],
    },
    {
      files: [
        { ...file, size: -1 },
      ],
    },
    { files: undefined },
    { time: '5' },
    {
      cursor: 'c'.repeat(201),
    },
    {
      devices: [
        {
          device: A,
          addedBy: 'x',
          added: 1,
          seen: 1,
        },
      ],
    },
  ]) {
    answer = {
      status: 200,
      body: {
        ...list,
        ...wrong,
      },
    }
    expect(await codeOf(storage.list()), JSON.stringify(wrong).slice(0, 80)).toBe('StorageError notStorage')
  }
  answer = { status: 200, body: list }
  expect(await storage.list()).toMatchObject({
    files: [
      { device: A, size: 6, tag: HASH },
    ],
  })
})

it('joins only the vault that it asked for', async () => {
  const access = {
    device: A,
    token: newSecret(),
  }
  answer = {
    status: 200,
    body: {
      vault: 'ff'.repeat(16),
    },
  }
  expect(await codeOf(join(address, newSecret(), access, VAULT))).toBe('StorageError notStorage')
  expect(await join(address, newSecret(), access, null)).toBe('ff'.repeat(16))
})

it('says which file it replaces or deletes, and takes only the answer for this one', async () => {
  answer = {
    status: 200,
    body: { hash: HASH },
  }
  await storage.put(A, FILE, 'none')
  await storage.put(A, FILE, { tag: 'old' })
  await storage.delete(B, 'old')
  expect(asked.map(({ method, url, headers }) => [
    method,
    url.slice(-16),
    headers['if-match'],
    headers['if-none-match'],
    headers.authorization,
  ])).toEqual([
    [
      'PUT',
      A,
      undefined,
      '*',
      'Bearer token',
    ],
    [
      'PUT',
      A,
      '"old"',
      undefined,
      'Bearer token',
    ],
    [
      'DELETE',
      B,
      '"old"',
      undefined,
      'Bearer token',
    ],
  ])
  expect(await codeOf(storage.put(A, FILE, 'any'))).toBe('StorageError conflict')
  answer = {
    status: 200,
    body: { hash: 'another' },
  }
  expect(await codeOf(storage.put(A, FILE, 'none'))).toBe('StorageError notStorage')
})

it('takes the tag also from a proxy that compresses', async () => {
  for (const etag of [`"${HASH}"`, `W/"${HASH}"`]) {
    answer = {
      status: 200,
      body: 'a file',
      headers: { etag },
    }
    expect(await storage.get(A)).toEqual({ bytes: FILE, tag: HASH })
  }
})

it('sends no login to an address that is not written as it should be', async () => {
  for (const wrong of [
    'http://vault.example',
    `${address}/`,
    `${address}/../x`,
    `${address}?x`,
  ])
    expect(await codeOf(serverStorage({ address: wrong, token: 'token' }, VAULT).list()), wrong).toBe('StorageError notStorage')
  expect(asked).toEqual([])
})
