import type { IncomingMessage, ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'
import { createServer } from 'node:http'
import { createServer as createSecureServer } from 'node:https'

// The part of Google Drive that y3p uses, in memory, for one account. It does what the real one did on 2026-12-29:
// it ignores conditions, takes a write for a file in the trash, and lists a deleted folder like an empty one. `lie`
// can answer in its place.

const realFetch = globalThis.fetch
const FOLDER = 'application/vnd.google-apps.folder'

export interface FakeFile {
  id: string
  name: string
  parent: string
  mimeType: string
  trashed: boolean
  bytes: Buffer
  createdMs: number
}

export interface FakeDriveRequest {
  method: string
  path: string
  query: URLSearchParams
  headers: IncomingMessage['headers']
  body: Buffer
}

export class FakeDrive {
  readonly files = new Map<string, FakeFile>()
  readonly requests: FakeDriveRequest[] = []
  /** The logins that are valid. */
  readonly tokens = new Set(['token-1'])
  account = { permissionId: '1234', emailAddress: 'ana@mail.example' }
  /** How many files are on one page. */
  page = 1000
  /** Answers instead of Drive, if it gives `true`. */
  lie: (request: FakeDriveRequest, response: ServerResponse) => boolean | Promise<boolean> = () => false
  address = ''
  /** In place of that of the browser: what is for Google comes here. */
  readonly fetch: typeof fetch = async (input, init) => await realFetch(String(input).replace('https://www.googleapis.com', this.address), init)
  #next = 0
  /** What happens on the page where people sign in. `asks`: it wants a click, so nobody gets in without a window. */
  person: 'signsIn' | 'asks' | 'refuses' | 'leavesBoxEmpty' = 'signsIn'
  /** The address of each visit to that page. */
  readonly visits: URL[] = []
  readonly #server

  /** `tls`: as `https`, like the real one, for a browser. */
  constructor(tls?: { key: string, cert: string }) {
    const answer = (request: IncomingMessage, response: ServerResponse) => {
      this.#answer(request, response).catch(() => response.destroy())
    }
    this.#server = tls
      ? createSecureServer(tls, answer)
      : createServer(answer)
  }

  static async start(tls?: { key: string, cert: string }): Promise<FakeDrive> {
    const fake = new FakeDrive(tls)
    await new Promise<void>(resolve => fake.#server.listen(0, '127.0.0.1', resolve))
    fake.address = `${tls
      ? 'https'
      : 'http'}://127.0.0.1:${(fake.#server.address() as AddressInfo).port}`
    return fake
  }

  /** For Chrome: Google is this one, and its certificate is good enough. */
  get args(): string[] {
    const { port } = new URL(this.address)
    return [
      `--host-resolver-rules=${['accounts.google.com', 'www.googleapis.com'].map(host => `MAP ${host} 127.0.0.1:${port}`).join(',')}`,
      '--ignore-certificate-errors',
    ]
  }

  /** From now on, everybody has to sign in again. */
  endLogins(): void {
    this.tokens.clear()
  }

  #signIn(asked: URL, response: ServerResponse): void {
    this.visits.push(asked)
    const { searchParams: query } = asked
    const isSilent = query.get('prompt') === 'none'
    const token = `token-${++this.#next}`
    let answer: Record<string, string>
    if (this.person === 'refuses' || (this.person === 'asks' && isSilent)) {
      answer = {
        error: isSilent
          ? 'interaction_required'
          : 'access_denied',
      }
    }
    else {
      this.tokens.add(token)
      answer = {
        access_token: token,
        token_type: 'Bearer',
        expires_in: '3599',
        scope: this.person === 'leavesBoxEmpty'
          ? 'openid'
          : `openid ${query.get('scope')}`,
      }
    }
    const back = new URLSearchParams({ ...answer, state: query.get('state') ?? '' })
    response.writeHead(302, { location: `${query.get('redirect_uri')}#${back}` }).end()
  }

  async stop(): Promise<void> {
    this.#server.closeAllConnections()
    await new Promise(resolve => this.#server.close(resolve))
  }

  add({ name, parent = 'root', bytes, createdMs }: { name: string, parent?: string, bytes?: Uint8Array, createdMs?: number }): FakeFile {
    const number = ++this.#next
    const file: FakeFile = {
      id: `id-${number}`,
      name,
      parent,
      mimeType: bytes
        ? 'application/octet-stream'
        : FOLDER,
      trashed: false,
      bytes: Buffer.from(bytes ?? []),
      createdMs: createdMs ?? 1_800_000_000_000 + number,
    }
    this.files.set(file.id, file)
    return file
  }

  /** Also because of a folder above it. */
  isTrashed(file: FakeFile): boolean {
    const parent = this.files.get(file.parent)
    return file.trashed || (!!parent && this.isTrashed(parent))
  }

  /** With everything in it. */
  delete(id: string): void {
    this.files.delete(id)
    for (const file of [
      ...this.files.values(),
    ]) {
      if (file.parent === id)
        this.delete(file.id)
    }
  }

  #shown(file: FakeFile) {
    const { id, name, mimeType, bytes, createdMs } = file
    return {
      id,
      name,
      mimeType,
      trashed: this.isTrashed(file),
      createdTime: new Date(createdMs).toISOString(),
      modifiedTime: new Date(createdMs).toISOString(),
      ...(mimeType !== FOLDER && {
        size: String(bytes.length),
        sha256Checksum: createHash('sha256').update(bytes).digest('hex'),
      }),
    }
  }

  async #answer(incoming: IncomingMessage, response: ServerResponse): Promise<void> {
    const url = new URL(incoming.url!, this.address)
    if (url.pathname === '/o/oauth2/v2/auth')
      return this.#signIn(url, response)
    // Every website and extension may ask Drive.
    response.setHeader('access-control-allow-origin', incoming.headers.origin ?? '*')
    response.setHeader('access-control-expose-headers', 'date')
    if (incoming.method === 'OPTIONS') {
      response.writeHead(200, {
        'access-control-allow-headers': 'authorization,content-type',
        'access-control-allow-methods': 'DELETE,GET,PATCH,POST',
      }).end()
      return
    }
    const chunks: Buffer[] = []
    for await (const chunk of incoming)
      chunks.push(chunk as Buffer)
    const request: FakeDriveRequest = {
      method: incoming.method!,
      path: url.pathname,
      query: url.searchParams,
      headers: incoming.headers,
      body: Buffer.concat(chunks),
    }
    this.requests.push(request)
    if (await this.lie(request, response))
      return
    const { method, path, query, headers, body } = request
    if (!this.tokens.has(headers.authorization?.replace('Bearer ', '') ?? ''))
      return failDrive(response, 401, 'authError')
    if (path === '/drive/v3/about')
      return json(response, { user: this.account })
    const upload = path.startsWith('/upload')
    const id = path.replace(/^(?:\/upload)?\/drive\/v3\/files\/?/, '')
    if (!id) {
      if (method === 'GET')
        return this.#list(query, response)
      const parts = upload
        ? partsOf(body, headers['content-type'] ?? '')
        : {
            meta: JSON.parse(body.toString()),
            bytes: undefined,
          }
      return json(response, this.#shown(this.add({
        name: parts.meta.name,
        parent: parts.meta.parents?.[0],
        bytes: parts.bytes,
      })))
    }
    const file = this.files.get(id)
    if (!file)
      return failDrive(response, 404, 'notFound')
    if (method === 'DELETE') {
      this.delete(id)
      response.writeHead(204).end()
      return
    }
    if (method === 'PATCH' && upload)
      file.bytes = body
    else if (method === 'PATCH')
      file.trashed = (JSON.parse(body.toString()) as { trashed: boolean }).trashed
    if (query.get('alt') === 'media') {
      response.writeHead(200, { 'content-type': file.mimeType }).end(file.bytes)
      return
    }
    json(response, this.#shown(file))
  }

  #list(query: URLSearchParams, response: ServerResponse): void {
    const text = query.get('q') ?? ''
    const parent = /'([^']+)' in parents/.exec(text)?.[1]
    const name = /name = '([^']+)'/.exec(text)?.[1]
    const type = /mimeType = '([^']+)'/.exec(text)?.[1]
    const found = [
      ...this.files.values(),
    ].filter(file =>
      (!parent || file.parent === parent)
      && (!name || file.name === name)
      && (!type || file.mimeType === type)
      && !this.isTrashed(file))
    const start = Number(query.get('pageToken') ?? 0)
    const end = start + this.page
    json(response, {
      incompleteSearch: false,
      files: found.slice(start, end).map(file => this.#shown(file)),
      ...(end < found.length && {
        nextPageToken: String(end),
      }),
    })
  }
}

function partsOf(body: Buffer, type: string): { meta: { name: string, parents?: string[] }, bytes: Buffer } {
  const edge = `--${/boundary=(.+)$/.exec(type)![1]}`
  const metaStart = body.indexOf('\r\n\r\n') + 4
  const metaEnd = body.indexOf(`\r\n${edge}`, metaStart)
  const start = body.indexOf('\r\n\r\n', metaEnd) + 4
  return {
    meta: JSON.parse(body.subarray(metaStart, metaEnd).toString()),
    bytes: body.subarray(start, body.lastIndexOf(`\r\n${edge}--`)),
  }
}

export function json(response: ServerResponse, value: unknown, status = 200): void {
  response.writeHead(status, { 'content-type': 'application/json; charset=UTF-8' }).end(JSON.stringify(value))
}

export function failDrive(response: ServerResponse, status: number, reason: string): void {
  json(response, {
    error: {
      code: status,
      message: 'secret words',
      errors: [
        { reason },
      ],
    },
  }, status)
}
