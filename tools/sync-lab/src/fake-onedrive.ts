import type { IncomingMessage, ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'
import { createServer } from 'node:http'
import { createServer as createSecureServer } from 'node:https'
import { json } from './fake-drive'

// The part of OneDrive that y3p uses, in memory, for one account: the folder of the app. It does what the real one did
// on 2026-12-29: it obeys `If-Match` but not `If-None-Match`, a write to a path makes the folders that are missing, and
// a download is a redirect to another host. That a write with `If-Match` is refused if there is no file is how HTTP
// wants it, and not tried there. `lie` can answer in its place. Its
// page to sign in says at once what `person` would do.

const GRAPH = 'graph.microsoft.com'
/** Where the bytes of files are. */
export const FILES = 'files.onedrive.example'
const LOGIN = 'login.microsoftonline.com'
const ROOT = '/v1.0/me/drive/special/approot'
/** Tests put that of this one in its place. */
const realFetch = globalThis.fetch

export interface FakeItem {
  id: string
  name: string
  /** `null` for the folder of the app */
  parent: string | null
  /** `null` for a folder */
  bytes: Buffer | null
  version: number
}

export interface FakeOneDriveRequest {
  method: string
  host: string
  path: string
  query: URLSearchParams
  headers: IncomingMessage['headers']
  body: Buffer
}

export class FakeOneDrive {
  readonly root: FakeItem = {
    id: 'APP!root',
    name: 'y3p',
    parent: null,
    bytes: null,
    version: 1,
  }

  readonly items = new Map([
    [this.root.id, this.root],
  ])

  readonly requests: FakeOneDriveRequest[] = []
  /** The logins that are valid. */
  readonly tokens = new Set(['token-1'])
  account = { tid: 'tenant', oid: '1234', preferred_username: 'ana@mail.example' }
  /** What happens on the page where people sign in. `asks`: it wants a click, so nobody gets in without a window. */
  person: 'signsIn' | 'asks' | 'refuses' | 'leavesBoxEmpty' = 'signsIn'
  /** The address of each visit to that page. */
  readonly visits: URL[] = []
  /** For each code that was given and not used yet, the visit. */
  readonly #codes = new Map<string, URLSearchParams>()
  /** The renewals that are valid, with the scope of each. */
  readonly renewals = new Map<string, string>()
  /** How many items are on one page. */
  page = 200
  /** `false`: a write gets the right answer, and nothing is stored. */
  isKeeping = true
  /** `ended`: what Microsoft has announced for April 2027. Graph gives the bytes, and the other addresses want a login. */
  downloads: 'redirect' | 'ended' = 'redirect'
  /** Answers instead of OneDrive, if it gives `true`. */
  lie: (request: FakeOneDriveRequest, response: ServerResponse) => boolean | Promise<boolean> = () => false
  address = ''
  #next = 0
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

  static async start(tls?: { key: string, cert: string }): Promise<FakeOneDrive> {
    const fake = new FakeOneDrive(tls)
    await new Promise<void>(resolve => fake.#server.listen(0, '127.0.0.1', resolve))
    fake.address = `${tls
      ? 'https'
      : 'http'}://127.0.0.1:${(fake.#server.address() as AddressInfo).port}`
    return fake
  }

  /** For Chrome: Microsoft is this one, and its certificate is good enough. */
  get args(): string[] {
    const { port } = new URL(this.address)
    return [
      `--host-resolver-rules=${[GRAPH, FILES, LOGIN].map(host => `MAP ${host} 127.0.0.1:${port}`).join(',')}`,
      '--ignore-certificate-errors',
    ]
  }

  /** For Node: every host is this one, so that nothing leaves the computer. */
  readonly fetch: typeof fetch = async (input, init) => {
    const url = new URL(String(input))
    return await realFetch(this.address + url.pathname + url.search, {
      ...init,
      headers: { ...init?.headers as Record<string, string>, 'x-host': url.host },
    })
  }

  /** From now on, everybody has to sign in again. */
  endLogins(): void {
    this.tokens.clear()
  }

  #signIn(asked: URL, response: ServerResponse): void {
    this.visits.push(asked)
    const { searchParams: query } = asked
    const isSilent = query.get('prompt') === 'none'
    const code = `code-${++this.#next}`
    const isIn = this.person !== 'refuses' && !(this.person === 'asks' && isSilent)
    if (isIn)
      this.#codes.set(code, query)
    const back = new URLSearchParams({
      ...(isIn
        ? { code }
        : {
            error: isSilent ? 'interaction_required' : 'access_denied',
          }),
      state: query.get('state') ?? '',
    })
    response.writeHead(302, { location: `${query.get('redirect_uri')}#${back}` }).end()
  }

  #redeem(form: URLSearchParams, response: ServerResponse): void {
    if (form.get('grant_type') === 'refresh_token') {
      const scope = this.renewals.get(form.get('refresh_token') ?? '')
      return scope === undefined
        ? json(response, { error: 'invalid_grant' }, 400)
        : this.#give(scope, response)
    }
    const code = form.get('code') ?? ''
    const visit = this.#codes.get(code)
    this.#codes.delete(code)
    const proof = createHash('sha256').update(form.get('code_verifier') ?? '').digest('base64url')
    if (!visit || proof !== visit.get('code_challenge') || ['client_id', 'redirect_uri'].some(name => form.get(name) !== visit.get(name)))
      return json(response, { error: 'invalid_grant' }, 400)
    this.#give(visit.get('scope') ?? '', response)
  }

  #give(scope: string, response: ServerResponse): void {
    const token = `token-${++this.#next}`
    this.tokens.add(token)
    const renewal = `renewal-${this.#next}`
    const isLasting = scope.split(' ').includes('offline_access')
    if (isLasting)
      this.renewals.set(renewal, scope)
    json(response, {
      access_token: token,
      token_type: 'Bearer',
      expires_in: 3599,
      scope: this.person === 'leavesBoxEmpty'
        ? 'openid profile'
        : scope.replace(' offline_access', ''),
      ...(isLasting && { refresh_token: renewal }),
      id_token: `x.${Buffer.from(JSON.stringify(this.account)).toString('base64url')}.x`,
    })
  }

  async stop(): Promise<void> {
    this.#server.closeAllConnections()
    await new Promise(resolve => this.#server.close(resolve))
  }

  add({ name, parent = this.root, bytes }: { name: string, parent?: FakeItem, bytes?: Uint8Array }): FakeItem {
    const item: FakeItem = {
      id: `APP!${++this.#next}`,
      name,
      parent: parent.id,
      bytes: bytes
        ? Buffer.from(bytes)
        : null,
      version: 1,
    }
    this.items.set(item.id, item)
    return item
  }

  /** With everything in it. */
  delete({ id }: FakeItem): void {
    this.items.delete(id)
    this.#in(id).forEach(item => this.delete(item))
  }

  /** What is at a path below the folder of the app. Upper case makes no difference. */
  at(path: string): FakeItem | undefined {
    return path.split('/').filter(Boolean).reduce<FakeItem | undefined>((folder, name) => folder && this.#child(folder, name), this.root)
  }

  #in(id: string): FakeItem[] {
    return [
      ...this.items.values(),
    ].filter(({ parent }) => parent === id)
  }

  #child(folder: FakeItem, name: string): FakeItem | undefined {
    return this.#in(folder.id).find(item => item.name.toLowerCase() === name.toLowerCase())
  }

  #tag = ({ id, version }: FakeItem): string => `"{${id}},${version}"`

  shown(item: FakeItem): Record<string, unknown> {
    const { id, name, bytes, version } = item
    return {
      id,
      name,
      eTag: this.#tag(item),
      size: bytes?.length ?? 0,
      lastModifiedDateTime: new Date(1_800_000_000_000 + version * 1000).toISOString(),
      ...(bytes
        ? {
            'file': {
              hashes: { quickXorHash: 'secret words' },
            },
            '@microsoft.graph.downloadUrl': `https://${FILES}/${encodeURIComponent(id)}?login=in-the-address`,
          }
        : {
            folder: { childCount: this.#in(id).length },
          }),
    }
  }

  async #answer(incoming: IncomingMessage, response: ServerResponse): Promise<void> {
    const url = new URL(incoming.url!, this.address)
    // Every website and extension may ask.
    response.setHeader('access-control-allow-origin', '*')
    response.setHeader('access-control-expose-headers', 'ETag, Location, Retry-After')
    if (incoming.method === 'OPTIONS') {
      response.writeHead(200, {
        'access-control-allow-headers': 'authorization,content-type,if-match',
        'access-control-allow-methods': 'DELETE,GET,PATCH,POST,PUT',
      }).end()
      return
    }
    if (incoming.headers.host === LOGIN && url.pathname === '/common/oauth2/v2.0/authorize')
      return this.#signIn(url, response)
    const chunks: Buffer[] = []
    for await (const chunk of incoming)
      chunks.push(chunk as Buffer)
    if (incoming.headers.host === LOGIN)
      return this.#redeem(new URLSearchParams(Buffer.concat(chunks).toString()), response)
    const { 'x-host': host = incoming.headers.host, ...headers } = incoming.headers
    const request: FakeOneDriveRequest = {
      method: incoming.method!,
      host: String(host),
      path: url.pathname,
      query: url.searchParams,
      headers,
      body: Buffer.concat(chunks),
    }
    this.requests.push(request)
    if (await this.lie(request, response))
      return
    if (request.host === FILES)
      return this.#download(this.items.get(decodeURIComponent(url.pathname.slice(1))), response)
    if (!this.tokens.has(headers.authorization?.replace('Bearer ', '') ?? ''))
      return failOneDrive(response, 401, 'InvalidAuthenticationToken')
    this.#graph(request, response)
  }

  #download(item: FakeItem | undefined, response: ServerResponse): void {
    if (this.downloads === 'ended')
      return void response.writeHead(401).end()
    if (!item?.bytes)
      return void response.writeHead(404).end()
    response.writeHead(200, { 'content-type': 'application/octet-stream' }).end(item.bytes)
  }

  #graph(request: FakeOneDriveRequest, response: ServerResponse): void {
    const { method, path, query, headers, body } = request
    const byId = /^\/v1\.0\/me\/drive\/items\/([^/:]+):\/([^/:]+):\/content$/.exec(path)
    if (byId) {
      const folder = this.items.get(byId[1]!)
      return folder
        ? this.#write(folder, byId[2]!, request, response)
        : failOneDrive(response, 404, 'itemNotFound')
    }
    const parent = /^\/v1\.0\/me\/drive\/items\/([^/:]+)\/children$/.exec(path)?.[1]
    if (parent && method === 'POST') {
      const folder = this.items.get(parent)
      const { name } = JSON.parse(body.toString()) as { name: string }
      if (!folder)
        return failOneDrive(response, 404, 'itemNotFound')
      return this.#child(folder, name)
        ? failOneDrive(response, 409, 'nameAlreadyExists')
        : json(response, this.shown(this.add({ name, parent: folder })), 201)
    }
    const [, place = '', what] = new RegExp(`^${ROOT}(?::/([^:]+)(?::|$))?(?:/(children|content))?$`).exec(path) ?? []
    if (!path.startsWith(ROOT))
      return failOneDrive(response, 400, 'invalidRequest')
    const item = this.at(place)
    if (method === 'PUT' && what === 'content') {
      const names = place.split('/')
      const name = names.pop()!
      if (!item && headers['if-match'])
        return failOneDrive(response, 412, 'resourceModified')
      const folder = names.reduce((folder, name) => this.#child(folder, name) ?? this.add({ name, parent: folder }), this.root)
      return this.#write(folder, name, request, response)
    }
    if (!item)
      return failOneDrive(response, 404, 'itemNotFound')
    // As the real one: a folder is only made in one with an id.
    if (method === 'POST')
      return failOneDrive(response, 400, 'invalidRequest')
    if (method === 'DELETE') {
      if (headers['if-match'] && headers['if-match'] !== this.#tag(item))
        return failOneDrive(response, 412, 'resourceModified')
      this.delete(item)
      return void response.writeHead(204).end()
    }
    if (what === 'children')
      return this.#list(item, path, query, response)
    if (what !== 'content')
      return json(response, this.shown(item))
    if (this.downloads === 'ended')
      return void response.writeHead(200).end(item.bytes)
    response.writeHead(302, {
      location: String(this.shown(item)['@microsoft.graph.downloadUrl']),
    }).end()
  }

  #write(folder: FakeItem, name: string, { query, headers, body }: FakeOneDriveRequest, response: ServerResponse): void {
    const before = this.#child(folder, name)
    if (before && query.get('@microsoft.graph.conflictBehavior') === 'fail')
      return failOneDrive(response, 409, 'nameAlreadyExists')
    if (before && headers['if-match'] && headers['if-match'] !== this.#tag(before))
      return failOneDrive(response, 412, 'resourceModified')
    if (!this.isKeeping) {
      return json(response, {
        ...this.shown({
          ...before ?? this.root,
          name,
          bytes: body,
        }),
      })
    }
    const item = before ?? this.add({ name, parent: folder, bytes: body })
    if (before) {
      before.bytes = body
      before.version++
    }
    json(response, this.shown(item), before
      ? 200
      : 201)
  }

  #list({ id }: FakeItem, path: string, query: URLSearchParams, response: ServerResponse): void {
    const found = this.#in(id)
    const start = Number(query.get('$skiptoken') ?? 0)
    const end = start + this.page
    json(response, {
      value: found.slice(start, end).map(item => this.shown(item)),
      ...(end < found.length && {
        '@odata.nextLink': `https://${GRAPH}${path}?$skiptoken=${end}`,
      }),
    })
  }
}

export function failOneDrive(response: ServerResponse, status: number, code: string): void {
  json(response, {
    error: {
      code,
      message: 'secret words',
    },
  }, status)
}
