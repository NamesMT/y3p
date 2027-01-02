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
  expect(flow.mock.calls.at(-1)![1]).toBe('hidden')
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
    // The extension asks for nothing that lasts longer than an hour.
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

describe('on a website', () => {
  const ONE = { type: 'oneDrive', id: 'tenant.person', name: 'ana@mail.example' } as const
  const idToken = `x.${new TextEncoder().encode(JSON.stringify({ tid: 'tenant', oid: 'person' })).toBase64({ alphabet: 'base64url', omitPadding: true })}.x`
  let local: Record<string, unknown>
  let logins: typeof import('./saved-logins')
  const send = vi.fn<(url: string, init: RequestInit) => Promise<Response>>()
  const formOf = (call: number) => new URLSearchParams(send.mock.calls[call]![1].body as string)
  /** The vaults that are open, with what they can open. */
  const open = new Set<number>()
  let device = 'a'
  let isOver = false
  /** The page loads again: nothing that was only in memory is left. */
  async function reload(): Promise<void> {
    vi.resetModules()
    const { usePlatform } = await import('../platform')
    const memory = valuesInMemory()
    session = memory.all
    const values = valuesInMemory()
    await values.set(local)
    local = values.all
    usePlatform({
      isWebsite: true,
      local: values,
      session: memory,
      signIn: {
        clients: { googleDrive: 'client', oneDrive: 'other' },
        returnAddress: () => REDIRECT,
        prepare: () => () => {},
        visit: async (address, way) => way !== 'hidden'
          ? await flow(address, way)
          : null,
      },
      permissions: {
        has: async () => true,
        ask: async () => true,
        keep,
      },
    })
    page = await import('./sign-in')
    logins = await import('./saved-logins')
    // In place of the core: whoever has another number cannot open it.
    const turn = (number: number, bytes: Uint8Array) => bytes.map(byte => byte ^ (number + 100))
    logins.sealLoginsWith({
      vaults: () => [...open].map(number => ({ number, device })),
      isOver: () => isOver,
      seal: async (number, plain) => open.has(number)
        ? turn(number, plain)
        : null,
      open: async (number, sealed) => open.has(number)
        ? turn(number, sealed)
        : null,
    })
  }
  beforeEach(async () => {
    local = {}
    device = 'a'
    isOver = false
    open.clear()
    open.add(1)
    vi.stubGlobal('fetch', send)
    let number = 0
    send.mockReset().mockImplementation(async () => Response.json({
      access_token: `token-${++number}`,
      refresh_token: `renewal-${number}`,
      expires_in: 3600,
      scope: 'openid profile Files.ReadWrite.AppFolder',
      id_token: idToken,
    }))
    await reload()
  })

  it('keeps the login of an open vault through a reload, and only sealed', async () => {
    await page.signIn('googleDrive', null)
    expect(Object.keys(local)).toEqual(['login-1'])
    expect(new TextDecoder().decode(local['login-1'] as Uint8Array)).not.toContain('token')
    await reload()
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ token: 'token-1' })
    expect(flow).toHaveBeenCalledOnce()
    // Somebody else, or a locked vault, gets nothing.
    await reload()
    expect(await page.loginFor({ ...ACCOUNT, id: '99' }, null)).toEqual({ why: 'signIn' })
    open.clear()
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'signIn' })
  })

  it('keeps it for a vault that was connected after signing in', async () => {
    open.clear()
    await page.signIn('googleDrive', null)
    expect(local).toEqual({})
    open.add(1)
    await page.loginFor(ACCOUNT, null)
    expect(local).toHaveProperty('login-1')
  })

  it('seals it again after the device got a new id', async () => {
    await page.signIn('googleDrive', null)
    delete local['login-1']
    await page.loginFor(ACCOUNT, null)
    expect(local).toEqual({})
    device = 'b'
    await page.loginFor(ACCOUNT, null)
    expect(local).toHaveProperty('login-1')
  })

  it('leaves nothing if sync is stopped or the vault deleted while it is written', async () => {
    isOver = true
    await page.signIn('googleDrive', null)
    expect(local).toEqual({})
    isOver = false
    local.forgotten = [1]
    await page.signIn('googleDrive', null)
    expect(local).toEqual({
      forgotten: [1],
    })
  })

  it('does not wait for a frozen page without end', async () => {
    vi.stubGlobal('navigator', {
      onLine: true,
      locks: {
        request: async () => Promise.reject(new DOMException('', 'TimeoutError')),
      },
    })
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'busy' })
    expect(await page.signIn('googleDrive', null)).toEqual({ why: 'busy' })
  })

  it('asks again if it cannot read what is saved', async () => {
    for (const text of [
      'null',
      'no JSON',
      '{}',
      JSON.stringify({
        account: 'googleDrive 1234',
        login: { token: 1 },
      }),
    ]) {
      local['login-1'] = new TextEncoder().encode(text).map(byte => byte ^ 101)
      expect(await page.loginFor(ACCOUNT, null), text).toEqual({ why: 'signIn' })
    }
  })

  it('renews a login that has ended in a brief window, until the service wants to ask', async () => {
    const active = { isActive: true }
    Object.assign(navigator, { userActivation: active })
    await page.signIn('googleDrive', null)
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    expect(flow).toHaveBeenCalledTimes(1)
    vi.useFakeTimers({ now: Date.now() + 60 * 60_000 })
    await reload()
    active.isActive = false
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    expect(flow).toHaveBeenCalledTimes(1)
    active.isActive = true
    expect(await page.renewBriefly(ACCOUNT)).toBe(true)
    expect(asked().get('prompt')).toBe('none')
    await reload()
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ token: 'token-2' })

    vi.setSystemTime(Date.now() + 60 * 60_000)
    // No network is no answer.
    flow.mockRejectedValueOnce(new Error('offline'))
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    flow.mockResolvedValueOnce(null)
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    expect(flow).toHaveBeenCalledTimes(4)
    await reload()
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'signIn' })
    expect(flow).toHaveBeenCalledTimes(4)
    await page.signIn('googleDrive', null)
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ token: 'token-5' })
  })

  it('opens no brief window late or beside another, and keeps what the user signed in to meanwhile', async () => {
    Object.assign(navigator, {
      userActivation: { isActive: true },
    })
    await page.signIn('googleDrive', null)
    vi.useFakeTimers({ now: Date.now() + 60 * 60_000 })
    await reload()
    const { platform } = await import('../platform')
    Object.assign(platform.signIn, {
      cancel: () => {},
    })
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    Object.assign(platform.signIn, { cancel: undefined })
    const locks = vi.spyOn(navigator.locks, 'request').mockImplementationOnce(async (...args: unknown[]) => {
      vi.setSystemTime(Date.now() + 6_000)
      return await (args.at(-1) as (lock: object) => unknown)({})
    })
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    expect(locks).toHaveBeenCalledTimes(1)
    expect(flow).toHaveBeenCalledTimes(1)

    flow.mockImplementationOnce(async () => {
      await page.signIn('googleDrive', ACCOUNT)
      return null
    })
    expect(await page.renewBriefly(ACCOUNT)).toBe(false)
    expect(flow.mock.calls.map(([, way]) => way)).toEqual(['window', 'brief', 'window'])
    await reload()
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ token: 'token-3' })
  })

  describe('in a brief window', () => {
    beforeEach(async () => {
      Object.assign(navigator, {
        userActivation: { isActive: true },
      })
      await page.signIn('googleDrive', null)
      vi.useFakeTimers({ now: Date.now() + 60 * 60_000 })
      await reload()
      flow.mockClear()
    })

    it('renews nothing for a vault that was locked meanwhile', async () => {
      vi.spyOn(navigator.locks, 'request').mockImplementationOnce(async (...args: unknown[]) => {
        open.clear()
        return await (args.at(-1) as (lock: object) => unknown)({})
      })
      expect(await page.renewBriefly(ACCOUNT)).toBe(false)
      expect(flow).not.toHaveBeenCalled()

      open.add(1)
      const back = answer()
      flow.mockImplementationOnce(async (url) => {
        open.clear()
        return await back(url)
      })
      expect(await page.renewBriefly(ACCOUNT)).toBe(false)
      expect(flow).toHaveBeenCalledOnce()
      expect(Object.values(session[LOGINS] ?? {})).toEqual([])
    })

    it('opens one at a time', async () => {
      const first = page.renewBriefly(ACCOUNT)
      const { promise, resolve } = Promise.withResolvers<null>()
      flow.mockImplementationOnce(async () => await promise)
      await vi.waitFor(() => expect(flow).toHaveBeenCalledOnce())
      expect(await page.renewBriefly(ACCOUNT)).toBe(false)
      expect(flow).toHaveBeenCalledOnce()
      resolve(null)
      expect(await first).toBe(false)
      expect(local['login-1']).toBe('asks')
    })

    it('does not ask again for another vault of the account', async () => {
      const ended = new TextEncoder().encode(JSON.stringify({
        account: 'googleDrive 1234',
        login: { token: 'old', until: 1 },
      })).map(byte => byte ^ 102)
      flow.mockResolvedValueOnce(null)
      expect(await page.renewBriefly(ACCOUNT)).toBe(false)
      local['login-2'] = ended
      open.add(2)
      expect(await page.renewBriefly(ACCOUNT)).toBe(false)
      expect(flow).toHaveBeenCalledOnce()
      expect(local['login-1']).toBe('asks')
    })

    it('notes nothing for a vault that has moved or is gone', async () => {
      const moved = new TextEncoder().encode(JSON.stringify({
        account: 'googleDrive 99',
        login: { token: 'other', until: Date.now() + 60 * 60_000 },
      })).map(byte => byte ^ 101)
      flow.mockImplementationOnce(async () => {
        local['login-1'] = moved
        return null
      })
      expect(await page.renewBriefly(ACCOUNT)).toBe(false)
      expect(local['login-1']).toBe(moved)
      delete local['login-1']
      flow.mockImplementationOnce(async () => {
        isOver = true
        return null
      })
      expect(await page.renewBriefly(ACCOUNT)).toBe(false)
      expect(flow).toHaveBeenCalledTimes(2)
      expect(local).toEqual({})
    })
  })

  it('deletes what another page has saved since', async () => {
    await page.signIn('googleDrive', null)
    await logins.forgetLogin(1)
    local['login-1'] = new Uint8Array(50)
    await logins.forgetLogin(1)
    expect(local).toEqual({})
  })

  it('renews with the newer of two renewals', async () => {
    flow.mockImplementation(answer({ access_token: '', code: 'once' }))
    await page.signIn('oneDrive', null)
    const old = local['login-1']
    vi.useFakeTimers({ now: Date.now() + 60_000 })
    await page.signIn('oneDrive', null)
    local['login-1'] = old
    vi.setSystemTime(Date.now() + 60 * 60_000)
    await page.loginFor(ONE, null)
    expect(formOf(2).get('refresh_token')).toBe('renewal-2')
  })

  it('deletes one that has ended, was refused, or is not needed', async () => {
    await page.signIn('googleDrive', null)
    await reload()
    expect(await page.loginFor(ACCOUNT, 'token-1')).toEqual({ why: 'signIn' })
    expect(local).toEqual({})
    await page.signIn('googleDrive', null)
    await reload()
    vi.useFakeTimers({ now: Date.now() + 56 * 60_000 })
    expect(await page.loginFor(ACCOUNT, null)).toEqual({ why: 'signIn' })
    expect(local).toEqual({})
    await page.signIn('googleDrive', null)
    await logins.forgetLogin(1)
    expect(local).toEqual({})
  })

  it('renews a login of Microsoft without a window', async () => {
    flow.mockImplementation(answer({ access_token: '', code: 'once' }))
    expect(await page.signIn('oneDrive', null)).toMatchObject({ id: ONE.id })
    expect(asked().get('scope')).toBe('openid profile Files.ReadWrite.AppFolder offline_access')
    await reload()
    expect(await page.loginFor(ONE, 'token-1')).toEqual({ token: 'token-2' })
    expect(Object.fromEntries(formOf(1))).toMatchObject({ client_id: 'other', grant_type: 'refresh_token', refresh_token: 'renewal-1' })
    // The next one is saved too.
    await reload()
    expect(await page.loginFor(ONE, 'token-2')).toEqual({ token: 'token-3' })
    expect(formOf(2).get('refresh_token')).toBe('renewal-2')
    expect(flow).toHaveBeenCalledOnce()
  })

  it('keeps the renewal while Microsoft cannot be reached, and deletes it when it is refused', async () => {
    flow.mockImplementation(answer({ access_token: '', code: 'once' }))
    await page.signIn('oneDrive', null)
    send.mockRejectedValueOnce(new TypeError('Failed to fetch'))
    expect(await page.loginFor(ONE, 'token-1')).toEqual({ why: 'offline' })
    send.mockResolvedValueOnce(new Response('', { status: 503 }))
    expect(await page.loginFor(ONE, 'token-1')).toEqual({ why: 'busy' })
    expect(local).toHaveProperty('login-1')
    send.mockResolvedValueOnce(Response.json({ error: 'invalid_grant' }, { status: 400 }))
    expect(await page.loginFor(ONE, 'token-1')).toEqual({ why: 'signIn' })
    expect(local).toEqual({})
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
