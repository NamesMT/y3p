import type { VaultView } from '@local/ui'
import type { UnlockAnswer, Vaults } from './vault/client-types'
import { expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'
import { useLocked } from './useLocked'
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
  const running = locked.withKey(1, { entry: 'aa', keeps: true }, run)
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  await locked.withPassword(RIGHT)
  await running
  expect(held).toContain('1/aa')
  await locked.withKey(1, { entry: 'aa' }, run)
  expect(held).toContain('1/aa')
  held.clear()

  const failing = locked.withKey(1, { entry: 'aa', keeps: true }, async () => {
    await run()
    throw new VaultError('Busy')
  })
  await vi.waitFor(() => expect(locked.question.value).not.toBeNull())
  await locked.withPassword(RIGHT)
  expect(await codeIn(failing)).toBe('Busy')
  expect(held.size).toBe(0)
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
  expect(vaults.run).toHaveBeenLastCalledWith(1, 'lockEntry', 'aa')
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
