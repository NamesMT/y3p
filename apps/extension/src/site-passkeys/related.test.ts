import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { canWorkEverywhere, maySend } from '../permissions'
import { limitedChecks, relatedOrigin } from './related'

vi.mock('../permissions', () => ({
  canWorkEverywhere: vi.fn(),
  maySend: vi.fn(),
}))

const origin = 'https://login.example.co.uk:8443'
const rpId = 'example.com'
const request = vi.fn<typeof fetch>()
const answer = (origins: unknown[]) => Response.json({ origins })

beforeEach(() => {
  vi.mocked(canWorkEverywhere).mockResolvedValue(true)
  vi.mocked(maySend).mockResolvedValue(true)
  request.mockReset().mockImplementation(async () => answer([origin]))
  vi.stubGlobal('fetch', (url: string, options?: RequestInit) => url === '/public-suffixes.txt'
    ? Promise.resolve(new Response('com\nuk\nco.uk\nde\nio\ngithub.io\napp.render.com'))
    : request(url, options))
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.unstubAllEnvs()
})

it('only asks the RP and sends no credentials or referrer', async () => {
  expect(await relatedOrigin(rpId, origin)).toBe(true)
  expect(request).toHaveBeenCalledExactlyOnceWith('https://example.com/.well-known/webauthn', expect.objectContaining({
    credentials: 'omit',
    referrerPolicy: 'no-referrer',
    cache: 'no-store',
    redirect: 'manual',
    method: 'GET',
  }))
})

it('requires the permission before asking and after the answer', async () => {
  vi.mocked(canWorkEverywhere).mockResolvedValueOnce(false)
  expect(await relatedOrigin(rpId, origin)).toBe(false)
  vi.stubEnv('FIREFOX', 'true')
  vi.mocked(maySend).mockResolvedValueOnce(false)
  expect(await relatedOrigin(rpId, origin)).toBe(false)
  expect(request).not.toHaveBeenCalled()
  vi.mocked(canWorkEverywhere).mockResolvedValueOnce(true).mockResolvedValueOnce(false)
  expect(await relatedOrigin(rpId, origin)).toBe(false)
  expect(request).toHaveBeenCalledOnce()
})

it('never requests a URL, IP address, unknown or public suffix, or ordinary parent', async () => {
  for (const host of [
    'example.com:123',
    'x@example.com',
    'example.com/',
    'example.com#',
    'example.com.',
    'localhost',
    '127.1',
    '[::1]',
    'com',
    'github.io',
    'app.render.com',
    'test.invalid',
    'example.co.uk',
    'login.example.co.uk',
  ])
    expect(await relatedOrigin(host, origin), host).toBe(false)
  for (const caller of [
    'http://example.de',
    'https://127.0.0.1',
    'https://github.io',
    `${origin}/`,
  ])
    expect(await relatedOrigin(rpId, caller), caller).toBe(false)
  expect(request).not.toHaveBeenCalled()
})

it('matches the whole origin, including the port', async () => {
  for (const caller of ['https://login.example.co.uk', 'https://example.co.uk:8443', 'https://other.login.example.co.uk:8443'])
    expect(await relatedOrigin(rpId, caller)).toBe(false)
})

it('allows five distinct registrable labels and still checks those labels on other domains', async () => {
  const first = [
    'bad',
    'https://co.uk',
    'https://one.com',
    'https://two.com',
    'https://three.com',
    'https://four.com',
  ]
  request.mockResolvedValueOnce(answer([...first, 'https://five.com', origin]))
  expect(await relatedOrigin(rpId, origin)).toBe(false)
  request.mockResolvedValueOnce(answer([
    ...first,
    'https://sub.example.de',
    'https://six.com',
    origin,
  ]))
  expect(await relatedOrigin(rpId, origin)).toBe(true)
})

it('rejects redirects, wrong status or MIME type, malformed lists, and truncated answers', async () => {
  const body = JSON.stringify({
    origins: [origin],
  })
  const headers = { 'Content-Type': 'Application/JSON; charset=utf-8' }
  for (const response of [
    Response.redirect('https://other.com'),
    new Response(body, { status: 201, headers }),
    new Response(body),
    Response.json([origin]),
    answer([origin, null]),
    new Response(body.padEnd(65537), { headers }),
    new Response(body.slice(0, -1), { headers }),
  ]) {
    request.mockResolvedValueOnce(response)
    expect(await relatedOrigin(rpId, origin)).toBe(false)
  }
  request.mockResolvedValueOnce(new Response(body.padEnd(65536), { headers }))
  expect(await relatedOrigin(rpId, origin)).toBe(true)
})

it('aborts a slow request', async () => {
  request.mockImplementationOnce(async (_, options) => new Promise((_, reject) => {
    options?.signal?.addEventListener('abort', () => reject(new Error('stopped')))
  }))
  expect(await relatedOrigin(rpId, origin)).toBe(false)
  expect(request).toHaveBeenCalledOnce()
}, 2000)

it('bounds parallel and repeated checks without caching an approval', async () => {
  const check = limitedChecks()
  const first = check(1, rpId, origin)
  expect(await check(1, rpId, origin)).toBe(false)
  expect(await first).toBe(true)
  request.mockImplementation(async () => answer([]))
  for (let i = 0; i < 20; i++)
    expect(await check(1, rpId, origin)).toBe(false)
  expect(request).toHaveBeenCalledTimes(16)
})
