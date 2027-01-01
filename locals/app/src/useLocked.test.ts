import type { EntryView, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { UnlockAnswer, Vaults } from './vault/client-types'
import { expect, it, vi } from 'vitest'
import { computed, effectScope, nextTick, ref } from 'vue'
import * as passkeys from './passkey'
import { useLocked } from './useLocked'
import { useVersions } from './useVersions'
import { codeOf, VaultError } from './vault/protocol'

const toasts: string[] = []
vi.mock('@local/ui', () => ({
  addedText: (name: string) => `added ${name}`,
  removedText: (name: string) => `removed ${name}`,
  toast(text: string) {
    toasts.push(text)
    return () => {}
  },
  vaultName: ({ name }: { name: string }) => name,
}))

const RIGHT = 'right password'

function setUp() {
  toasts.length = 0
  const views = ref(['Home', 'Work'].map((name, at) => ({
    number: at + 1,
    name,
    open: true,
    hasPasskey: false,
  } as VaultView)))
  /** The keys that the worker has now */
  const held = new Set<string>()
  const log: string[] = []
  async function open(key: string, given: object): Promise<UnlockAnswer> {
    if (new TextDecoder().decode((given as { password: Uint8Array }).password) !== RIGHT)
      return { type: 'wrong', tries: 1, wait: 0 }
    held.add(key)
    log.push(`open ${key}`)
    return { type: 'right' }
  }
  async function close(key: string) {
    held.delete(key)
    log.push(`close ${key}`)
  }
  const vaults = {
    views,
    entries: () => ref([
      {
        id: 'aa',
        name: 'Bank',
        inTrashSince: null,
        locked: true,
        sealed: ['password'],
        conflicts: [],
      },
      {
        id: 'bb',
        name: 'Shop',
        locked: false,
        sealed: [],
        conflicts: [],
      },
    ]),
    kit: () => ref({ kind: 'normal' }),
    passkey: async () => null,
    run: vi.fn(),
    openEntry: vi.fn((number: number, entry: string, given: object) => open(`${number}/${entry}`, given)),
    closeEntry: (number: number, entry: string) => close(`${number}/${entry}`),
    openAll: (number: number, given: object) => open(String(number), given),
    closeAll: (number: number) => close(String(number)),
    holdsAll: (number: number) => held.has(String(number)),
  }
  const locked = effectScope(true).run(() => useLocked(vaults as unknown as Vaults))!
  /** Something that needs this key */
  const needs = (...keys: string[]) => vi.fn(async () => {
    if (keys.some(key => !held.has(key)))
      throw new VaultError('Locked')
    return 'done'
  })
  return {
    locked,
    vaults,
    views,
    held,
    log,
    needs,
  }
}
const codeIn = (run: Promise<unknown>) => run.then(() => 'done', codeOf)

it('asks only if a key is missing, and drops it after the action', async () => {
  const { locked, held, log, needs } = setUp()
  expect(await locked.withKey(1, { entry: 'bb' }, needs())).toBe('done')
  expect(locked.question.value).toBeNull()
  expect(log).toEqual([])

  const run = needs('1/aa')
  const running = locked.withKey(1, { entry: 'aa', host: 'https://bank.example' }, run)
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({
    type: 'ask',
    name: 'Bank',
    vaultName: 'Home',
    host: 'https://bank.example',
    canUseKit: true,
  }))
  await locked.withPassword('wrong')
  expect(locked.wrong.value!()).toBe('This is not the master password of this vault.')
  expect(run).toHaveBeenCalledTimes(1)
  await locked.withPassword(RIGHT)
  expect(await running).toBe('done')
  expect(locked.question.value).toBeNull()
  expect(held.size).toBe(0)
  // Each time
  const again = locked.withKey(1, { entry: 'aa' }, run)
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  locked.giveUp()
  expect(await codeIn(again)).toBe('GivenUp')
})

it('leaves the key to a form, unless the action fails', async () => {
  const { locked, held, needs } = setUp()
  const run = needs('1/aa')
  const form = {}
  const running = locked.withKey(1, { entry: 'aa', keeps: form }, run)
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  await locked.withPassword(RIGHT)
  await running
  expect(held).toContain('1/aa')
  await locked.withKey(1, { entry: 'aa' }, run)
  expect(held).toContain('1/aa')
  locked.letGo(form)
  expect(held.size).toBe(0)

  const failing = locked.withKey(1, { entry: 'aa', keeps: {} }, async () => {
    await run()
    throw new VaultError('Busy')
  })
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  await locked.withPassword(RIGHT)
  expect(await codeIn(failing)).toBe('Busy')
  expect(held.size).toBe(0)
})

it('keeps a key until the last form or page lets go', async () => {
  const { locked, held, needs } = setUp()
  const run = needs('1/aa')
  const [versions, form] = [{}, {}]
  const running = locked.withKey(1, { entry: 'aa', keeps: versions }, run)
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  await locked.withPassword(RIGHT)
  await running
  // A draft of the same entry opens without a question, and then the versions close.
  await locked.withKey(1, { entry: 'aa', keeps: form }, run)
  locked.letGo(versions)
  expect(held).toContain('1/aa')
  locked.letGo(form)
  expect(held.size).toBe(0)
})

it('ends the question of a page that closes, and nobody has its key', async () => {
  const { locked, vaults, views, held, needs } = setUp()
  const versions = useVersions({
    ...vaults,
    run: needs('1/aa'),
  } as unknown as Vaults, locked, computed(() => views.value[0]!), vaults.entries() as unknown as Ref<EntryView[]>)
  versions.open('aa')
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  versions.close()
  expect(locked.question.value).toBeNull()

  // Also while the answer is being checked.
  versions.open('aa')
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  const trying = locked.withPassword(RIGHT)
  versions.close()
  await trying
  expect(held.size).toBe(0)
})

it('has no key left if the worker opened it, but the answer failed', async () => {
  const { locked, vaults, held } = setUp()
  vaults.openEntry.mockImplementationOnce(async (number, entry) => {
    held.add(`${number}/${entry}`)
    throw new VaultError('Unknown')
  })
  locked.lock(1, 'aa')
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  await locked.withPassword(RIGHT)
  expect(locked.wrong.value).toBeDefined()
  expect(held.size).toBe(0)
})

it('cannot be cancelled once the entry is being locked', async () => {
  const { locked, vaults } = setUp()
  const { promise, resolve } = Promise.withResolvers<void>()
  vaults.run.mockImplementationOnce(async () => {
    await promise
    return { unsealedCopies: 1, copies: [] }
  })
  locked.lock(1, 'aa')
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  const trying = locked.withPassword(RIGHT)
  await vi.waitFor(() => expect(vaults.run).toHaveBeenCalled())
  expect(locked.changing.value).toBe(true)
  locked.giveUp()
  resolve()
  await trying
  expect(locked.result.value).toEqual({ unsealedCopies: 1, copies: [] })
  expect(locked.changing.value).toBe(false)
  locked.giveUp()
  expect(locked.question.value).toBeNull()
})

it('asks for each vault', async () => {
  const { locked, held, needs } = setUp()
  const running = locked.withAll([1, 2], { entry: 'aa' }, needs('1', '2'))
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({ vaultName: 'Home', name: 'Bank' }))
  await locked.withPassword(RIGHT)
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({ vaultName: 'Work', name: 'Bank' }))
  await locked.withPassword(RIGHT)
  expect(await running).toBe('done')
  expect(held.size).toBe(0)

  const given = locked.withAll([1, 2], {}, needs('1', '2'))
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({ vaultName: 'Home', count: 1 }))
  await locked.withPassword(RIGHT)
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({ vaultName: 'Work' }))
  locked.giveUp()
  expect(await codeIn(given)).toBe('GivenUp')
  expect(held.size).toBe(0)
})

it('closes the question when the vault locks, and a key that comes too late', async () => {
  const { locked, vaults, views, held, log, needs } = setUp()
  const run = needs('1/aa')
  const running = locked.withKey(1, { entry: 'aa' }, run)
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  views.value = views.value.map(view => ({ ...view, open: view.number !== 1 }))
  expect(locked.question.value).toBeNull()
  expect(await codeIn(running)).toBe('GivenUp')

  const other = locked.withKey(2, { entry: 'aa' }, needs('2/aa'))
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  const { promise, resolve } = Promise.withResolvers<void>()
  vaults.openEntry.mockImplementationOnce(async (number, entry) => {
    await promise
    held.add(`${number}/${entry}`)
    return { type: 'right' }
  })
  const trying = locked.withPassword(RIGHT)
  await vi.waitFor(() => expect(vaults.openEntry).toHaveBeenCalledTimes(1))
  locked.giveUp()
  expect(await codeIn(other)).toBe('GivenUp')
  log.length = 0
  // The next one waits for that, or its key would go too.
  const next = locked.withKey(2, { entry: 'aa' }, needs('2/aa'))
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  const second = locked.withPassword(RIGHT)
  await nextTick()
  resolve()
  await Promise.all([trying, second])
  expect(await next).toBe('done')
  expect(log).toEqual(['close 2/aa', 'open 2/aa', 'close 2/aa'])
})

it('locks an entry, and says what still has no lock', async () => {
  const { locked, vaults, held } = setUp()
  vaults.run.mockResolvedValueOnce({
    unsealedCopies: 2,
    copies: ['a'],
  })
  locked.lock(1, 'aa')
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({ type: 'lock' }))
  await locked.withPassword(RIGHT)
  expect(vaults.run).toHaveBeenLastCalledWith(1, 'lockEntry', 'aa', [])
  expect(locked.result.value).toEqual({
    unsealedCopies: 2,
    copies: ['a'],
  })
  expect(held.size).toBe(0)
  await locked.deleteCopies()
  expect(vaults.run).toHaveBeenLastCalledWith(1, 'deleteCopies', ['a'])
  expect(locked.result.value).toEqual({ unsealedCopies: 1, copies: [] })
  locked.done()
  expect(locked.question.value).toBeNull()
  expect(toasts).toEqual(['added Bank'])

  // The question stays if it did not work.
  vaults.run.mockRejectedValueOnce(new VaultError('DiskFull'))
  locked.unlock(1, 'aa')
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({ type: 'remove' }))
  await locked.withPassword(RIGHT)
  expect(locked.failed.value!()).toContain('space')
  expect(held.size).toBe(0)
  await locked.withPassword(RIGHT)
  expect(locked.question.value).toBeNull()
  expect(toasts).toEqual(['added Bank', 'removed Bank'])
})

it('offers the lock for the password and the passkey of the same account together', async () => {
  const { locked, vaults, held } = setUp()
  const [bank] = vaults.entries().value
  const account = {
    ...bank!,
    kind: 'password',
    locked: false,
    sealed: [],
    canEdit: true,
    account: 'alex',
    websites: [
      { address: 'https://bank.example', subdomains: true },
    ],
    hasPassword: false,
    sitePasskey: null,
  }
  const passkey = {
    rpId: 'bank.example',
    credentialId: 'AA',
    userHandle: 'AA',
    userName: 'alex',
    displayName: '',
    createdAt: 0,
  }
  vaults.entries = () => ref([
    { ...account, hasPassword: true },
    { ...account, id: 'cc', sitePasskey: passkey },
    {
      ...account,
      id: 'dd',
      account: 'sam',
      hasPassword: true,
    },
  ]) as never
  vaults.run.mockResolvedValue({ unsealedCopies: 0, copies: [] })
  for (const [together, others] of [
    [
      true,
      ['cc'],
    ],
    [false, []],
  ] as const) {
    locked.lock(1, 'aa')
    await vi.waitFor(() => expect(locked.question.value).toMatchObject({ type: 'lock', companion: 'passkey', hasSitePasskey: false }))
    expect(locked.lockTogether.value).toBe(true)
    locked.lockTogether.value = together
    await locked.withPassword(RIGHT)
    expect(vaults.run).toHaveBeenLastCalledWith(1, 'lockEntry', 'aa', others)
    expect(held.size).toBe(0)
    locked.done()
  }
  locked.lock(1, 'cc')
  await vi.waitFor(() => expect(locked.question.value).toMatchObject({ companion: 'password', hasSitePasskey: true }))
})

it('asks for the request of a website also while the key is there', async () => {
  const { locked, held } = setUp()
  const site = 'https://bank.example'
  held.add('1')
  const run = vi.fn(async () => 'signed')
  const approval = {
    website: site,
    entry: 'a',
    name: 'Bank',
    account: 'alex',
  }
  const signed = locked.confirmed(1, approval, run)
  await vi.waitFor(() => expect(locked.question.value).toMatchObject(approval))
  expect(run).not.toHaveBeenCalled()
  await locked.withPassword(RIGHT)
  expect(await signed).toBe('signed')
  expect(held.size).toBe(0)
})

it('says once that the rest got the lock, and at once if a copy still lacks it', async () => {
  const { locked, vaults, views } = setUp()
  views.value.forEach(view => view.hasPasskey = true)
  const passkey = vi.spyOn(vaults, 'passkey')
  vaults.run.mockResolvedValueOnce({ unsealedCopies: 0, copies: [] })
  await locked.lockRest(1, 'aa')
  expect(toasts).toEqual(['added Bank'])
  expect(locked.question.value).toBeNull()

  toasts.length = 0
  const unsealed = {
    unsealedCopies: 1,
    copies: ['a'],
  }
  vaults.run.mockResolvedValueOnce(unsealed)
  await locked.lockRest(1, 'aa')
  expect(locked.question.value).toMatchObject({ type: 'lock', name: 'Bank' })
  expect(locked.result.value).toEqual(unsealed)
  expect(toasts).toEqual([])
  locked.done()
  expect(toasts).toEqual(['added Bank'])
  expect(passkey).not.toHaveBeenCalled()
})

it.each([true, false])('starts device verification on the sign-in click and offers the form only on failure (success %s)', async (success) => {
  const { locked, vaults, held } = setUp()
  const device = { id: 'aa', salt: 'bb', lockSalt: 'cc' }
  const secret = new Uint8Array(32)
  const approve = vi.spyOn(passkeys, 'askPasskey').mockResolvedValueOnce(success ? secret : 'none')
  const open = vi.spyOn(vaults, 'openAll')
  if (success) {
    open.mockImplementationOnce(async (number, given) => {
      expect(given).toEqual({ passkey: secret })
      held.add(String(number))
      return { type: 'right' }
    })
  }
  vi.stubGlobal('document', {
    hasFocus: () => true,
  })
  try {
    const run = vi.fn(async () => held.has('1'))
    const signed = locked.confirmed(1, {
      website: 'https://bank.example',
      entry: 'a',
      name: 'Bank',
      account: 'alex',
      device,
    }, run)
    expect(approve).toHaveBeenCalledWith(device, expect.any(AbortSignal), 'lock')
    expect(locked.question.value).toBeNull()
    expect(run).not.toHaveBeenCalled()
    if (!success) {
      await vi.waitFor(() => expect(locked.question.value?.hasPasskey).toBe(true))
      expect(open).not.toHaveBeenCalled()
      expect(run).not.toHaveBeenCalled()
      await locked.withPassword(RIGHT)
    }
    expect(await signed).toBe(true)
    expect(locked.question.value).toBeNull()
    expect(held.size).toBe(0)
  }
  finally {
    approve.mockRestore()
    vi.unstubAllGlobals()
  }
})
