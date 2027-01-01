import type { EntryView, VaultView } from '@local/ui'
import type { Vaults } from '../vault/client'
import type { SiteAnswer, SiteCall, WaitingCall } from './types'
import type { SiteChannel } from './useSiteCall'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { effectScope, ref } from 'vue'
import { VaultError } from '../vault/protocol'
import { useSiteCall } from './useSiteCall'

const withPasskeys = vi.hoisted(() => ({
  numbers: [1],
}))
vi.mock('../passkey', () => ({
  hasPasskeys: () => true,
}))
vi.mock('./known', () => ({
  withSitePasskeys: async () => withPasskeys.numbers,
}))
vi.mock('../fill/match', () => ({
  publicSuffixes: async () => () => false,
}))
vi.mock('./names', () => ({
  websiteOf: async (origin: string) => origin,
}))

const GET: SiteCall = {
  type: 'get',
  isConditional: false,
  rpId: null,
  challenge: 'AA',
  allow: [],
  verification: 'preferred',
  timeout: null,
  prf: null,
  prfFor: {},
  wantsAppid: false,
}
const CREATE: SiteCall = {
  type: 'create',
  rpId: null,
  rpName: 'Shop',
  challenge: 'AA',
  user: { id: 'QQ', name: 'alex', displayName: 'Alex' },
  exclude: [],
  verification: 'preferred',
  timeout: null,
  prf: null,
  wantsCredProps: false,
}

function entryOf(more: Partial<EntryView> = {}): EntryView {
  return {
    id: 'aa',
    kind: 'password',
    name: 'Shop',
    account: 'alex',
    websites: [],
    icon: null,
    hue: null,
    inTrashSince: null,
    locked: false,
    sealed: [],
    hasPassword: false,
    sitePasskey: {
      rpId: 'shop.example',
      credentialId: 'Aw',
      userHandle: 'QQ',
      userName: 'alex',
      displayName: 'Alex',
      createdAt: 1,
    },
    ...more,
  } as EntryView
}

const scopes: { stop: () => void }[] = []

function setUp(call: SiteCall, { entries = [], open = true, until = Date.now() + 60_000 }: { entries?: EntryView[], open?: boolean, until?: number } = {}) {
  const log: string[] = []
  const views = ref([
    {
      number: 1,
      name: 'Home',
      open,
      backup: { state: 'none', kitSaved: false },
    } as VaultView,
  ])
  const list = ref(entries)
  const held = new Set<number>()
  const vaults = {
    views,
    isReady: ref(true),
    problems: ref([]),
    passkey: vi.fn(async () => ({
      id: 'aa',
      salt: 'bb',
      lockSalt: 'cc',
      typedAt: Date.now(),
    })),
    entries: () => list,
    sync: () => ref(null),
    holdsAll: (number: number) => held.has(number),
    async openAll(number: number) {
      held.add(number)
      return { type: 'right' }
    },
    closeAll: vi.fn(async (number: number) => { held.delete(number) }),
    run: vi.fn(async (_: number, name: string, ..._args: unknown[]): Promise<unknown> => {
      log.push(name)
      return name === 'createSitePasskey'
        ? {
            entry: 'bb',
            json: { id: 'new' },
          }
        : { id: 'signed' }
    }),
  }
  const isThere = ref(true)
  const answers: SiteAnswer[] = []
  const channel: SiteChannel = {
    async answer(_, answer) {
      log.push(`answer ${answer.type}`)
      answers.push(answer)
      return isThere.value
    },
    isWaiting: async () => isThere.value,
    async hold(_, isHeld) {
      log.push(isHeld
        ? 'hold'
        : 'let go')
    },
    close: () => log.push('close'),
  }
  const confirmed = vi.fn((_number: number, _website: unknown, run: () => Promise<unknown>) => run())
  const waiting: WaitingCall = {
    id: 'x',
    call,
    asker: {
      tabId: 1,
      frameId: 0,
      documentId: 'd',
      windowId: 1,
      origin: 'https://shop.example',
      topOrigin: null,
    },
    until,
  }
  const scope = effectScope(true)
  const request = scope.run(() => useSiteCall(vaults as unknown as Vaults, {
    confirmed,
    giveUp: () => {},
  } as never, waiting, channel))!
  scopes.push(scope)
  return {
    request,
    vaults,
    log,
    answers,
    isThere,
    confirmed,
    list,
    views,
    scope,
    waiting,
  }
}
beforeEach(() => {
  withPasskeys.numbers = [1]
})
afterEach(() => {
  scopes.splice(0).forEach(scope => scope.stop())
  vi.useRealTimers()
})
const isAt = (request: ReturnType<typeof useSiteCall>, step: string | null) => vi.waitFor(() => expect(request.step.value).toBe(step))

it('saves a passkey before the website gets it', async () => {
  const { request, log, vaults, confirmed } = setUp(CREATE)
  await isAt(request, 'create')
  await request.create({ vault: 1, name: 'Shop', locks: false })
  expect(log).toEqual([
    'hold',
    'createSitePasskey',
    'answer credential',
    'close',
    'let go',
  ])
  expect(vaults.run.mock.calls[0]!.at(-1)).toBe(false)
  expect(confirmed).not.toHaveBeenCalled()
})

it('gives the website nothing if saving fails, and the user can try again', async () => {
  const { request, log, answers, vaults } = setUp(CREATE)
  await isAt(request, 'create')
  vaults.run.mockRejectedValueOnce(new VaultError('DiskFull'))
  await request.create({ vault: 1, name: 'Shop', locks: false })
  expect(answers).toEqual([])
  expect(request.problem.value!()).toContain('space')
  expect(request.step.value).toBe('create')
  expect(log).toEqual(['hold', 'let go'])
  await request.create({ vault: 1, name: 'Shop', locks: false })
  expect(answers).toMatchObject([
    { type: 'credential' },
  ])
})

it('says that the passkey is only saved', async () => {
  const gone = setUp(CREATE)
  await isAt(gone.request, 'create')
  gone.vaults.run.mockImplementationOnce(async () => {
    gone.isThere.value = false
    return {
      entry: 'bb',
      json: { id: 'new' },
    }
  })
  await gone.request.create({ vault: 1, name: 'Shop', locks: false })
  expect(gone.request.step.value).toBe('savedOnly')
  expect(gone.log).not.toContain('close')

  // The answer of the worker got lost.
  const lost = setUp(CREATE)
  await isAt(lost.request, 'create')
  lost.vaults.run.mockImplementationOnce(async () => {
    lost.list.value = [
      entryOf({ id: 'bb' }),
    ]
    throw new VaultError('NotKnown')
  })
  await lost.request.create({ vault: 1, name: 'Shop', locks: false })
  expect(lost.request.step.value).toBe('savedOnly')
  expect(lost.answers).toEqual([
    { type: 'refused', name: 'NotAllowedError' },
  ])
})

it('saves nothing for a page that is gone', async () => {
  const { request, isThere, vaults } = setUp(CREATE)
  await isAt(request, 'create')
  isThere.value = false
  await request.create({ vault: 1, name: 'Shop', locks: false })
  expect(vaults.run).not.toHaveBeenCalled()
  expect(request.step.value).toBe('pageGone')
})

it('signs in, and asks who it is only if that is needed', async () => {
  const passkey = {
    vault: 1,
    vaultName: null,
    entry: entryOf(),
  }
  const plain = setUp(GET, {
    entries: [passkey.entry],
  })
  await isAt(plain.request, 'signIn')
  await plain.request.signIn(passkey, false)
  expect(plain.answers).toEqual([
    {
      type: 'credential',
      json: { id: 'signed' },
    },
  ])
  expect(plain.confirmed).not.toHaveBeenCalled()

  for (const [call, wants, entry] of [
    [
      { ...GET, verification: 'required' },
      false,
      passkey.entry,
    ],
    [
      {
        ...GET,
        prf: { first: 'AA', second: null },
      },
      false,
      passkey.entry,
    ],
    [GET, true, passkey.entry],
    [
      GET,
      false,
      entryOf({ locked: true }),
    ],
  ] as const) {
    const asked = setUp(call as SiteCall, {
      entries: [entry],
    })
    await isAt(asked.request, 'signIn')
    await asked.request.signIn({ ...passkey, entry }, wants)
    expect(asked.confirmed).toHaveBeenCalledOnce()
    expect(asked.vaults.run.mock.calls[0]!.at(-1)).toEqual({ isVerified: true, backedUp: false })
  }
})

it.each([
  ['none', false],
  ['unknown', false],
  ['behind', false],
  ['fine', true],
  ['synced', true],
] as const)('reports the backup status when signing in (%s)', async (state, backedUp) => {
  const entry = entryOf()
  const { request, views, vaults } = setUp(GET, {
    entries: [entry],
  })
  await isAt(request, 'signIn')
  views.value[0]!.backup = { state } as VaultView['backup']
  await request.signIn({ vault: 1, vaultName: null, entry })
  expect(vaults.run.mock.calls[0]!.at(-1)).toEqual({ isVerified: false, backedUp })
})

it.each(['cancel', 'dispose'] as const)('drops a proof even if unlocking finishes after %s', async (why) => {
  const { request, vaults, scope } = setUp(GET, {
    entries: [
      entryOf(),
    ],
  })
  await isAt(request, 'signIn')
  const done = Promise.withResolvers<void>()
  const open = vaults.openAll
  vaults.openAll = async (number) => {
    await done.promise
    return open(number)
  }
  request.opened(1, {
    password: new Uint8Array(),
  })
  if (why === 'cancel')
    await request.cancel()
  else
    scope.stop()
  done.resolve()
  await vi.waitFor(() => expect(vaults.closeAll).toHaveBeenCalledWith(1))
  expect(vaults.holdsAll(1)).toBe(false)
})

it('asks for verification only for the passkey whose prf result the website wants', async () => {
  const first = entryOf()
  const other = entryOf({
    id: 'bb',
    sitePasskey: { ...first.sitePasskey!, credentialId: 'BA' },
  })
  const { request, confirmed } = setUp({
    ...GET,
    allow: ['Aw', 'BA'],
    prfFor: {
      BA: { first: 'Aw', second: null },
    },
  }, {
    entries: [first, other],
  })
  await isAt(request, 'signIn')
  const [plain, required] = request.passkeys.value
  expect(required?.verification).toBe('required')
  expect(plain?.verification).toBe('preferred')
  await request.signIn(plain!)
  expect(confirmed).not.toHaveBeenCalled()
})

it('asks for confirmation with the new name and account when the user chooses to verify', async () => {
  const { request, confirmed, vaults } = setUp(CREATE)
  await isAt(request, 'create')
  await request.create({
    vault: 1,
    name: 'Saved login',
    locks: false,
    verify: true,
  })
  expect(confirmed).toHaveBeenCalledWith(1, {
    website: 'https://shop.example',
    name: 'Saved login',
    account: 'alex',
    entry: null,
  }, expect.any(Function))
  expect(vaults.run.mock.calls[0]!.at(-1)).toBe(true)
})

it('takes the password that opened the vault here for an answer', async () => {
  const { request, views, list, confirmed, vaults } = setUp({ ...GET, verification: 'required' }, { open: false })
  await isAt(request, 'locked')
  views.value = [
    { number: 1, name: 'Home', open: true } as VaultView,
  ]
  list.value = [
    entryOf(),
  ]
  request.opened(1, {
    password: new Uint8Array(),
  })
  await isAt(request, 'signIn')
  await request.signIn({
    vault: 1,
    vaultName: null,
    entry: entryOf(),
  }, true)
  expect(confirmed).not.toHaveBeenCalled()
  expect(vaults.holdsAll(1)).toBe(false)
  expect(vaults.run.mock.calls[0]!.at(-1)).toEqual({ isVerified: true, backedUp: false })
})

it('forgets that when the vault locks', async () => {
  const { request, views, list, confirmed } = setUp({ ...GET, verification: 'required' }, {
    entries: [
      entryOf(),
    ],
  })
  await isAt(request, 'signIn')
  request.opened(1, {
    password: new Uint8Array(),
  })
  await vi.waitFor(() => expect(request.passkeys.value[0]?.verification).toBe('confirmed'))
  views.value = [
    { number: 1, name: 'Home', open: false } as VaultView,
  ]
  views.value = [
    { number: 1, name: 'Home', open: true } as VaultView,
  ]
  list.value = [
    entryOf(),
  ]
  await isAt(request, 'signIn')
  await request.signIn({
    vault: 1,
    vaultName: null,
    entry: entryOf(),
  }, false)
  expect(confirmed).toHaveBeenCalledOnce()
})

it('leaves to the browser what nothing here can answer', async () => {
  withPasskeys.numbers = []
  const none = setUp(GET)
  await vi.waitFor(() => expect(none.answers).toEqual([
    { type: 'browser' },
  ]))
  expect(none.log.at(-1)).toBe('close')
  // For another website
  const other = setUp({ ...CREATE, rpId: 'other.example' })
  await vi.waitFor(() => expect(other.answers).toEqual([
    { type: 'browser' },
  ]))
})

it('says which passkey the website has already', async () => {
  const { request, answers } = setUp({
    ...CREATE,
    exclude: ['Aw'],
  }, {
    entries: [
      entryOf(),
    ],
  })
  await isAt(request, 'exists')
  await request.leaveExisting()
  expect(answers).toEqual([
    { type: 'refused', name: 'InvalidStateError' },
  ])
})

it('ends when the time is over', async () => {
  vi.useFakeTimers()
  const { request, answers } = setUp(GET, {
    entries: [
      entryOf(),
    ],
    until: Date.now() + 1500,
  })
  await vi.advanceTimersByTimeAsync(1000)
  expect(request.step.value).toBe('signIn')
  await vi.advanceTimersByTimeAsync(1000)
  expect(request.step.value).toBe('time')
  expect(answers).toEqual([
    { type: 'refused', name: 'NotAllowedError' },
  ])
})

it('gives only one answer', async () => {
  const { request, answers } = setUp(GET, {
    entries: [
      entryOf(),
    ],
  })
  await isAt(request, 'signIn')
  await Promise.all([
    request.toBrowser(),
    request.cancel(),
    request.signIn({
      vault: 1,
      vaultName: null,
      entry: entryOf(),
    }),
  ])
  expect(answers).toEqual([
    { type: 'browser' },
  ])
})

it('starts required device verification in the click, with no verification during preparation', async () => {
  const { request, views, vaults, confirmed } = setUp({ ...GET, verification: 'required' }, {
    entries: [
      entryOf(),
    ],
  })
  views.value[0]!.hasPasskey = true
  await vi.waitFor(() => expect(vaults.passkey).toHaveBeenCalledWith(1))
  expect(confirmed).not.toHaveBeenCalled()
  const key = request.passkeys.value[0]!
  expect(request.needsDeviceClick(key)).toBe(true)
  expect(request.needsDeviceClick({ ...key, verification: 'preferred' })).toBe(false)
  expect(request.needsDeviceClick({
    ...key,
    verification: 'preferred',
    entry: entryOf({ locked: true }),
  })).toBe(true)
  const done = request.signIn(key, true)
  expect(confirmed.mock.calls[0]?.[1]).toMatchObject({
    device: { id: 'aa', lockSalt: 'cc' },
  })
  await done
})

it.each(['preferred', 'discouraged'] as const)('a click signs in without a second check for %s, even with a device enrolled', async (verification) => {
  const { request, views, vaults, confirmed } = setUp({ ...GET, verification }, {
    entries: [
      entryOf(),
    ],
  })
  views.value[0]!.hasPasskey = true
  await isAt(request, 'signIn')
  await request.signIn(request.passkeys.value[0]!, false)
  expect(confirmed).not.toHaveBeenCalled()
  expect(vaults.run.mock.calls[0]!.at(-1)).toMatchObject({ isVerified: false })
})

it.each([
  { verification: 'required' as const },
  {
    prf: {
      eval: { first: 'AA', second: null },
    },
  },
])('starts the device check directly from Create passkey when needed for %j', async (options) => {
  const { request, views, confirmed, vaults } = setUp({
    ...CREATE,
    ...options,
  })
  views.value[0]!.hasPasskey = true
  await isAt(request, 'create')
  expect(confirmed).not.toHaveBeenCalled()
  const done = request.create({ vault: 1, name: 'Shop', locks: false })
  expect(confirmed.mock.calls[0]?.[1]).toMatchObject({
    device: { id: 'aa', lockSalt: 'cc' },
  })
  await done
  expect(vaults.run.mock.calls[0]!.at(-1)).toBe(true)
})
