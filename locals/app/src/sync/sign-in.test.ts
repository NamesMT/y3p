import type { Platform } from '../platform'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { valuesInMemory } from '../memory'
import { GOOGLE, GRAPH, LOGINS } from './names'

const ACCOUNT = { type: 'googleDrive', id: '1234', name: 'ana@mail.example' } as const
const REDIRECT = 'https://abc.chromiumapp.org/'

const driveAccount = vi.fn(async (_login: unknown): Promise<{ id: string, name: string }> => ACCOUNT)
vi.mock('./drive', () => ({
  driveAccount: (login: unknown) => driveAccount(login),
  SCOPE: 'files',
}))

let session: Record<string, unknown>
const keep = vi.fn(async (_addresses: string[]) => {})
/** What Google answers, by the address that was asked. */
const flow = vi.fn<Platform['signIn']['visit']>()
function answer(more: Record<string, string> = {}) {
  return async (url: string) =>
    `${REDIRECT}#${new URLSearchParams({
      access_token: `token-${flow.mock.calls.length}`,
      expires_in: '3599',
      scope: 'openid files',
      state: new URL(url).searchParams.get('state')!,
      ...more,
    })}`
}
const asked = () => new URL(flow.mock.calls.at(-1)![0]).searchParams

let fire: Record<string, () => void>
const maySend = vi.fn<() => Promise<boolean>>()
let page: typeof import('./sign-in')
beforeEach(async () => {
  fire = {}
  vi.stubGlobal('addEventListener', (name: string, run: () => void) => fire[name] = run)
  vi.stubGlobal('navigator', {
    onLine: true,
    locks: {
      request: async (...args: unknown[]) => await (args.at(-1) as (lock: object) => unknown)({}),
    },
  })
  flow.mockReset().mockImplementation(answer())
  driveAccount.mockReset().mockResolvedValue(ACCOUNT)
  maySend.mockReset().mockResolvedValue(true)
  vi.resetModules()
  const { usePlatform } = await import('../platform')
  const memory = valuesInMemory()
  session = memory.all
  const platform = {
    local: valuesInMemory(),
    session: memory,
    signIn: {
      clients: { googleDrive: 'client', oneDrive: 'other' },
      returnAddress: () => REDIRECT,
      visit: flow,
    },
    permissions: {
      has: async () => true,
      ask: async () => true,
      keep,
      maySend,
    },
  }
  usePlatform(platform)
  page = await import('./sign-in')
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it('asks nobody for a login while no data may leave the browser', async () => {
  maySend.mockResolvedValue(false)
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'permission' })
  expect(flow).not.toHaveBeenCalled()
})

it('signs in with a window, and then needs none', async () => {
  expect(await page.signIn('googleDrive', null)).toEqual(ACCOUNT)
  expect(Object.fromEntries(asked())).toMatchObject({
    client_id: 'client',
    response_type: 'token',
    redirect_uri: REDIRECT,
    prompt: 'select_account',
  })
  expect(asked().has('login_hint')).toBe(false)
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ token: 'token-1' })
  expect(flow).toHaveBeenCalledTimes(1)
})

it('takes no answer to another question, and none without the files', async () => {
  flow.mockImplementation(answer({ state: 'other' }))
  expect(await page.signIn('googleDrive', null)).toEqual({ why: 'closed' })
  flow.mockImplementation(answer({ access_token: '' }))
  expect(await page.signIn('googleDrive', null)).toEqual({ why: 'closed' })
  flow.mockResolvedValue(null)
  expect(await page.signIn('googleDrive', null)).toEqual({ why: 'closed' })
  flow.mockImplementation(answer({ scope: 'openid files.readonly' }))
  expect(await page.signIn('googleDrive', null)).toEqual({ why: 'notAllowed' })
  expect(session).toEqual({})
})

it('keeps nothing of another account', async () => {
  driveAccount.mockResolvedValue({ id: '99', name: 'other@mail.example' })
  expect(await page.signIn('googleDrive', ACCOUNT)).toEqual({ why: 'account' })
  expect(asked().get('login_hint')).toBe(ACCOUNT.name)
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'signIn' })
  expect(session).toEqual({})
})

it('says what Google Drive said', async () => {
  // The class of this copy of the modules
  const { StorageError } = await import('./storage')
  driveAccount.mockRejectedValue(new StorageError('offline'))
  expect(await page.signIn('googleDrive', null)).toEqual({ why: 'offline' })
  expect(session).toEqual({})
})

it('renews a login without a window: before it ends, and when Google does not take it any more', async () => {
  vi.useFakeTimers()
  await page.signIn('googleDrive', null)
  vi.advanceTimersByTime(54 * 60_000)
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ token: 'token-1' })
  vi.advanceTimersByTime(2 * 60_000)
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ token: 'token-2' })
  expect(flow.mock.calls.at(-1)![1]).toBe(false)
  expect(asked().get('prompt')).toBe('none')
  // Another page has renewed it already.
  expect(await page.loginFor(ACCOUNT, 'token-1')).toEqual({ token: 'token-2' })
  expect(await page.loginFor(ACCOUNT, 'token-2')).toEqual({ token: 'token-3' })
})

it('forgets what Google does not take any more, so that “Sign in” opens the window', async () => {
  await page.signIn('googleDrive', null)
  flow.mockResolvedValue(`${REDIRECT}#error=interaction_required`)
  expect(await page.loginFor(ACCOUNT, 'token-1')).toEqual({ why: 'signIn' })
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'signIn' })
})

it('asks for no sign-in if there is only no network, or the page closes', async () => {
  flow.mockRejectedValue(new Error('Authorization page could not be loaded.'))
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'offline' })
  expect(await page.signIn('googleDrive', null)).toEqual({ why: 'offline' })
  flow.mockResolvedValue(null)
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'signIn' })
  fire.pagehide!()
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'busy' })
  // It can come back.
  fire.pageshow!()
  expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'signIn' })
})

it('forgets the logins with the last vault there', async () => {
  // Of this copy of the modules
  const { releasePermissions } = await import('./permission')
  await page.signIn('googleDrive', null)
  await releasePermissions(async () => [GOOGLE])
  expect(session).toHaveProperty(LOGINS)
  await releasePermissions(async () => [])
  expect(session).toEqual({})
  expect(keep).toHaveBeenLastCalledWith([])
})

describe('at Microsoft', () => {
  const ONE = { type: 'oneDrive', id: 'tenant.person', name: 'ana@mail.example' } as const
  const idToken = (claims: object) => `x.${new TextEncoder().encode(JSON.stringify(claims)).toBase64({ alphabet: 'base64url', omitPadding: true })}.x`
  let given: Record<string, unknown>
  const send = vi.fn<(url: string, init: RequestInit) => Promise<Response>>()
  beforeEach(() => {
    given = {
      access_token: 'token',
      expires_in: 3600,
      scope: 'openid profile https://graph.microsoft.com/Files.ReadWrite.AppFolder',
      id_token: idToken({ tid: 'tenant', oid: 'person', preferred_username: 'ana@mail.example' }),
    }
    flow.mockImplementation(answer({ access_token: '', code: 'once' }))
    send.mockReset().mockImplementation(async () => Response.json(given))
    vi.stubGlobal('fetch', send)
  })

  it('trades the code for a login, with a proof that only this page has', async () => {
    expect(await page.signIn('oneDrive', null)).toEqual(ONE)
    expect(Object.fromEntries(asked())).toMatchObject({
      client_id: 'other',
      response_type: 'code',
      code_challenge_method: 'S256',
      prompt: 'select_account',
    })
    const [url, init] = send.mock.calls[0]!
    expect(url).toBe('https://login.microsoftonline.com/common/oauth2/v2.0/token')
    expect(init).toMatchObject({ redirect: 'manual', credentials: 'omit' })
    const form = new URLSearchParams(init.body as string)
    expect(form.get('code')).toBe('once')
    const proof = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(form.get('code_verifier')!))
    expect(asked().get('code_challenge')).toBe(new Uint8Array(proof).toBase64({ alphabet: 'base64url', omitPadding: true }))
    expect(asked().toString()).not.toContain(form.get('code_verifier'))
    // It is asked for nothing that lasts longer than an hour.
    expect(asked().get('scope')).toBe('openid profile Files.ReadWrite.AppFolder')
    expect(await page.loginFor(ONE, null)).toEqual({ token: 'token' })
    // The same id at the other service is somebody else.
    expect(await page.loginFor({ ...ONE, type: 'googleDrive' }, null)).toEqual({ why: 'signIn' })
  })

  it('takes no login without the folder, or without saying whose it is', async () => {
    given.scope = 'openid profile'
    expect(await page.signIn('oneDrive', null)).toEqual({ why: 'notAllowed' })
    given.scope = 'Files.ReadWrite.AppFolder'
    for (const id of [
      undefined,
      'x',
      'x.%.x',
      idToken({ tid: 'tenant' }),
      idToken({ tid: 'a/b', oid: 'person' }),
    ]) {
      given.id_token = id
      expect(await page.signIn('oneDrive', null), String(id)).toEqual({ why: 'notStorage' })
    }
    expect(session).toEqual({})
  })

  it('says what went wrong', async () => {
    send.mockResolvedValue(new Response('<html>', { status: 200 }))
    expect(await page.signIn('oneDrive', null)).toEqual({ why: 'notStorage' })
    send.mockResolvedValue(new Response('{}', { status: 400 }))
    expect(await page.signIn('oneDrive', null)).toEqual({ why: 'closed' })
    send.mockResolvedValue(new Response('', { status: 503 }))
    expect(await page.signIn('oneDrive', null)).toEqual({ why: 'busy' })
    send.mockRejectedValue(new TypeError('Failed to fetch'))
    expect(await page.signIn('oneDrive', null)).toEqual({ why: 'offline' })
  })
})

it('reserves the window in the click before waiting for permissions or PKCE', async () => {
  const { platform } = await import('../platform')
  const { withPermission } = await import('./permission')
  const release = vi.fn()
  const prepare = vi.fn(() => release)
  platform.signIn.prepare = prepare
  flow.mockResolvedValue(null)
  vi.stubGlobal('navigator', { locks: navigator.locks, onLine: false })
  const result = withPermission(GRAPH, () => page.signIn('oneDrive', null))
  expect(prepare).toHaveBeenCalledOnce()
  expect(flow).not.toHaveBeenCalled()
  expect(await result).toEqual({ why: 'closed' })
  expect(release).toHaveBeenCalledOnce()
})
