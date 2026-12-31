import type { AuthenticationResponseJSON, RegistrationResponseJSON, WebAuthnCredential } from '@simplewebauthn/server'
import type { IncomingMessage, ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import type { Descriptor, Shape } from './shapes.ts'
import { Buffer } from 'node:buffer'
import { randomBytes } from 'node:crypto'
import { createServer } from 'node:http'
import { createServer as createSecureServer } from 'node:https'
import { verifyAuthenticationResponse, verifyRegistrationResponse } from '@simplewebauthn/server'
import { framePage, websitePage } from './pages.ts'
import { shapes } from './shapes.ts'

export { PRF_FIRST, PRF_SECOND } from './shapes.ts'

// A website for the tests of site passkeys. It registers and signs in with real challenges, and verifies every answer
// with `@simplewebauthn/server`, which has nothing of our code. It keeps every answer, so that a test can send a
// changed one, and each challenge works once: after the answer that was accepted. One that was refused doesn't use it
// up, so that a test can send changed answers first and the right one after them.

export interface LabOptions {
  /** The host of the website. Chrome finds every name that ends in `.localhost` on this computer. */
  host?: string
  /** The RP ID in the options. Without it, the host. */
  rpId?: string
  /** Serve the website’s exact origin at the RP’s /.well-known/webauthn. */
  publishOrigin?: boolean
  /** The host of another website, which shows the pages of the lab in frames. */
  embedder?: string
  /** https, with a certificate that the browser must be told to accept, or http. */
  secure?: boolean
}

export interface Verdict {
  verified: boolean
  /** Why it was refused. */
  error: string | null
  userName: string | null
}

/** An answer that reached the lab, accepted or not. */
export interface Answer extends Verdict {
  kind: 'registration' | 'authentication'
  /** The page that got the options, or `null` if the challenge was unknown. */
  page: string | null
  json: unknown
  /** What `toJSON()` of the credential gave in the page. */
  toJSON: unknown
  credentialId: string | null
  userVerified: boolean | null
  backedUp: boolean | null
  aaguid: string | null
  counter: number | null
  /** From `clientDataJSON`. */
  origin: string | null
  crossOrigin: boolean | null
  topOrigin: string | null
  /** `prf`, `credProps` and the others, as the page sent them. */
  extensions: Record<string, unknown> | null
}

export interface StoredCredential {
  credential: WebAuthnCredential
  userId: string
  userName: string
  page: string
  aaguid: string
  backedUp: boolean
}

export interface Lab {
  rpId: string
  origin: string
  embedderOrigin: string
  /** A page of the website: `button`, `autofill`, `abort`, `bare`, `exclude`, `prf`, `strict`, `appid`, `shape-…`, and the frames `frame-same` and `frame-sandbox`. */
  url: (path: string) => string
  /** A page of the other website: `frame-allow`, `frame-deny`, `frame-get-only` and `frame-nested`, each with the website's `button` in a frame. `?inner=/strict` takes another page. */
  embedderUrl: (path: string) => string
  /** Every page of the website that asks. */
  pages: string[]
  /** Every answer so far, in order. */
  answers: Answer[]
  /** The registered passkeys, by id. */
  credentials: Map<string, StoredCredential>
  /** Sends an answer as a page does. */
  send: (json: unknown, toJSON?: unknown) => Promise<Verdict>
  close: () => Promise<void>
}

interface Ceremony {
  kind: Answer['kind']
  page: string
  shape: Shape
  user: { id: string, name: string } | null
  allowed: string[] | null
  appid: string | null
  isUsed: boolean
}

const LIMIT = 1_000_000

const b64 = (data: Uint8Array) => data.toBase64({ alphabet: 'base64url', omitPadding: true })

async function read(request: IncomingMessage): Promise<any> {
  let size = 0
  const chunks: Buffer[] = []
  for await (const chunk of request as AsyncIterable<Buffer>) {
    size += chunk.length
    if (size > LIMIT)
      throw new Error('Too large')
    chunks.push(chunk)
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'))
}

function clientData(json: any): any {
  try {
    return JSON.parse(new TextDecoder().decode(Uint8Array.fromBase64(json.response.clientDataJSON, { alphabet: 'base64url' })))
  }
  catch {
    return null
  }
}

export async function startLab({ host = 'shop.localhost', rpId = host, publishOrigin = false, embedder = 'news.localhost', secure = true }: LabOptions = {}): Promise<Lab> {
  const scheme = secure
    ? 'https'
    : 'http'
  const ceremonies = new Map<string, Ceremony>()
  const users = new Map<string, string>()
  const credentials = new Map<string, StoredCredential>()
  const answers: Answer[] = []
  const pages = Object.keys(shapes)
  let origin = ''
  let embedderOrigin = ''

  function options(body: any): unknown {
    const shape = shapes[body.page]
    if (!shape || (body.kind !== 'registration' && body.kind !== 'authentication'))
      throw new Error('Unknown page')
    const name = typeof body.name === 'string' && body.name
      ? body.name
      : null
    const isNew = name !== null && !users.has(name)
    if (isNew)
      users.set(name, b64(randomBytes(16)))
    const user = name === null
      ? null
      : {
          id: users.get(name)!,
          name,
        }
    if (body.kind === 'registration' && user === null)
      throw new Error('No name')
    const mine: Descriptor[] = [
      ...credentials.values(),
    ]
      .filter(stored => stored.userId === user?.id)
      .map(({ credential }) => ({
        type: 'public-key',
        id: credential.id,
        ...credential.transports
          ? { transports: credential.transports }
          : {},
      }))
    const challenge = b64(randomBytes(32))
    const input = {
      challenge,
      rpId,
      origin,
      user: { id: user?.id ?? '', name: user?.name ?? '', displayName: user?.name ?? '' },
      mine,
      variant: typeof body.variant === 'string'
        ? body.variant
        : null,
    }
    const made: any = body.kind === 'registration'
      ? shape.create(input)
      : shape.get(input)
    const allowed = made.allowCredentials?.length
      ? made.allowCredentials.map(({ id }: Descriptor) => id)
      : null
    // Without a list, the website learns who signs in from the passkey.
    const asked = body.kind === 'registration' || allowed
      ? user
      : null
    ceremonies.set(challenge, {
      kind: body.kind,
      page: body.page,
      shape,
      user: asked,
      allowed,
      appid: made.extensions?.appid ?? null,
      isUsed: false,
    })
    return made
  }

  async function verify(json: any, toJSON: unknown): Promise<Verdict> {
    const data = clientData(json)
    const ceremony = typeof data?.challenge === 'string'
      ? ceremonies.get(data.challenge)
      : undefined
    const kind: Answer['kind'] = data?.type === 'webauthn.create'
      ? 'registration'
      : 'authentication'
    const answer: Answer = {
      kind,
      page: ceremony?.page ?? null,
      json,
      toJSON,
      verified: false,
      error: null,
      userName: null,
      credentialId: typeof json?.id === 'string'
        ? json.id
        : null,
      userVerified: null,
      backedUp: null,
      aaguid: null,
      counter: null,
      origin: data?.origin ?? null,
      crossOrigin: data?.crossOrigin ?? null,
      topOrigin: data?.topOrigin ?? null,
      extensions: json?.clientExtensionResults ?? null,
    }
    answers.push(answer)
    try {
      if (!ceremony)
        throw new Error('Unknown challenge')
      if (ceremony.isUsed)
        throw new Error('The challenge was used')
      // Verification yields. Another answer can have finished before this one.
      const accept = (): void => {
        if (ceremony.isUsed)
          throw new Error('The challenge was used')
        ceremony.isUsed = true
      }
      if (ceremony.kind !== kind)
        throw new Error('Another kind of answer')
      if (data.crossOrigin === true && typeof data.topOrigin !== 'string')
        throw new Error('In a frame of another website, without topOrigin')
      const common = {
        expectedChallenge: data.challenge as string,
        expectedOrigin: origin,
        expectedTopOrigin: embedderOrigin,
        requireUserVerification: ceremony.shape.requireUV,
      }
      if (kind === 'registration') {
        const { verified, registrationInfo } = await verifyRegistrationResponse({
          ...common,
          response: json as RegistrationResponseJSON,
          expectedRPID: rpId,
          supportedAlgorithmIDs: ceremony.shape.algorithms,
        })
        if (!verified || !registrationInfo)
          throw new Error('Not verified')
        if (credentials.has(registrationInfo.credential.id))
          throw new Error('The passkey is registered already')
        const { credential, userVerified, credentialBackedUp, aaguid } = registrationInfo
        accept()
        credentials.set(credential.id, {
          credential,
          userId: ceremony.user!.id,
          userName: ceremony.user!.name,
          page: ceremony.page,
          aaguid,
          backedUp: credentialBackedUp,
        })
        Object.assign(answer, {
          userVerified,
          backedUp: credentialBackedUp,
          aaguid,
          counter: credential.counter,
          userName: ceremony.user!.name,
        })
      }
      else {
        const stored = credentials.get(json.id)
        if (!stored)
          throw new Error('Unknown passkey')
        if (ceremony.allowed && !ceremony.allowed.includes(json.id))
          throw new Error('A passkey that the options did not allow')
        if (ceremony.user && ceremony.user.id !== stored.userId)
          throw new Error('The passkey of another user')
        const handle = json.response?.userHandle
        if (handle !== undefined && handle !== null && handle !== stored.userId)
          throw new Error('Another user handle')
        const { verified, authenticationInfo } = await verifyAuthenticationResponse({
          ...common,
          response: json as AuthenticationResponseJSON,
          expectedRPID: ceremony.appid && json.clientExtensionResults?.appid === true
            ? ceremony.appid
            : rpId,
          credential: stored.credential,
        })
        if (!verified)
          throw new Error('Not verified')
        accept()
        stored.credential.counter = authenticationInfo.newCounter
        Object.assign(answer, {
          userVerified: authenticationInfo.userVerified,
          backedUp: authenticationInfo.credentialBackedUp,
          aaguid: stored.aaguid,
          counter: authenticationInfo.newCounter,
          userName: stored.userName,
        })
      }
      answer.verified = true
    }
    catch (error) {
      answer.error = error instanceof Error
        ? error.message
        : String(error)
    }
    return { verified: answer.verified, error: answer.error, userName: answer.userName }
  }

  const listed = [...pages, 'frame-same', 'frame-sandbox']

  async function answer(request: IncomingMessage, response: ServerResponse): Promise<void> {
    const host = request.headers.host ?? ''
    const { pathname, searchParams } = new URL(request.url ?? '/', `${scheme}://${host}`)
    const here = `${scheme}://${host}`
    // A sandboxed frame has no origin, so it asks the lab as another website.
    const send = (status: number, body: string, type = 'text/html; charset=utf-8'): void => {
      response.writeHead(status, { 'content-type': type, 'cache-control': 'no-store', 'access-control-allow-origin': '*' }).end(body)
    }
    const json = (body: unknown) => send(200, JSON.stringify(body), 'application/json')
    if (publishOrigin && host === rpId && request.method === 'GET' && pathname === '/.well-known/webauthn') {
      return json({
        origins: [origin],
      })
    }
    const inner = `${origin}${searchParams.get('inner') ?? '/button'}`
    if (here === embedderOrigin) {
      const frames: Record<string, string> = {
        '/frame-allow': framePage('Frame with allow', inner, { allow: 'publickey-credentials-get; publickey-credentials-create' }),
        '/frame-get-only': framePage('Frame that allows only get', inner, { allow: 'publickey-credentials-get' }),
        '/frame-deny': framePage('Frame without allow', inner, { allow: null }),
        '/frame-nested': framePage('Frame in a frame', `${embedderOrigin}/frame-allow?inner=${encodeURIComponent(searchParams.get('inner') ?? '/button')}`, { allow: 'publickey-credentials-get; publickey-credentials-create' }),
      }
      const page = frames[pathname]
      return page
        ? send(200, page)
        : send(404, 'Not found')
    }
    if (here !== origin)
      return send(421, 'Another host')
    if (request.method === 'OPTIONS') {
      response.writeHead(204, { 'access-control-allow-origin': '*', 'access-control-allow-headers': 'content-type', 'access-control-allow-methods': 'POST' }).end()
      return
    }
    if (request.method === 'POST') {
      try {
        const body = await read(request)
        if (pathname === '/api/options')
          return json(options(body))
        if (pathname === '/api/answer')
          return json(await verify(body.json, body.toJSON ?? null))
      }
      catch (error) {
        return send(400, JSON.stringify({
          error: String(error),
        }), 'application/json')
      }
      return send(404, 'Not found')
    }
    if (pathname === '/')
      return send(200, websitePage('button', listed))
    if (pathname === '/app-id') {
      return json({
        trustedFacets: [
          {
            version: { major: 1, minor: 0 },
            ids: [origin],
          },
        ],
      })
    }
    if (pathname === '/frame-same')
      return send(200, framePage('Frame of the same website', inner, { allow: null }))
    if (pathname === '/frame-sandbox')
      return send(200, framePage('Sandboxed frame', inner, { allow: 'publickey-credentials-get; publickey-credentials-create', sandbox: 'allow-scripts allow-forms' }))
    const page = pathname.slice(1)
    if (shapes[page])
      return send(200, websitePage(page, listed))
    send(404, 'Not found')
  }

  const handle = (request: IncomingMessage, response: ServerResponse) => {
    answer(request, response).catch(() => response.destroy())
  }
  const server = secure
    ? createSecureServer((await import('@local/browser-tests')).certificate(), handle)
    : createServer(handle)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  const { port } = server.address() as AddressInfo
  origin = `${scheme}://${host}:${port}`
  embedderOrigin = `${scheme}://${embedder}:${port}`

  return {
    rpId,
    origin,
    embedderOrigin,
    url: path => `${origin}${path}`,
    embedderUrl: path => `${embedderOrigin}${path}`,
    pages,
    answers,
    credentials,
    send: (json, toJSON = null) => verify(json, toJSON),
    close: () => new Promise((resolve) => {
      server.closeAllConnections()
      server.close(() => resolve())
    }),
  }
}
