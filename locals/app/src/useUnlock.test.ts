import type { VaultView } from '@local/ui'
import type { Vaults } from './vault/client'
import { waits } from '@local/ui'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { effectScope, ref } from 'vue'
import { askForBoth, askPasskey } from './passkey'
import { useUnlock } from './useUnlock'

vi.mock('@local/ui', async () => {
  const { reactive } = await import('vue')
  return {
    waits: reactive({ password: 0 }),
  }
})
vi.mock('./passkey', () => ({
  hasPasskeys: () => true,
  askPasskey: vi.fn(),
  askForBoth: vi.fn(),
}))

const week = 7 * 24 * 3_600_000
const typedAt = Date.UTC(2026, 0, 1)
beforeEach(() => {
  waits.password = week
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  vi.clearAllMocks()
})

async function setup(opened?: () => void) {
  vi.stubGlobal('addEventListener', vi.fn())
  vi.stubGlobal('removeEventListener', vi.fn())
  vi.spyOn(Date, 'now').mockReturnValue(typedAt + week - 1)
  const unlock = vi.fn()
  const vaults = {
    lastLocked: () => 0,
    settings: () => ref({ lockAfter: 30 }),
    waitFor: async () => 0,
    passkey: async () => ({ typedAt }),
    unlock,
  } as unknown as Vaults
  const scope = effectScope()
  const current = ref({ number: 1, open: false } as VaultView)
  const screen = scope.run(() => useUnlock(vaults, current, vi.fn(), { opened }))!
  await vi.waitFor(() => expect(screen.state.passkey).toBe('ready'))
  return { screen, unlock, scope }
}

it('requires the password when the week ends on the lock screen', async () => {
  const { screen, unlock, scope } = await setup()
  vi.mocked(Date.now).mockReturnValue(typedAt + week)
  expect(await screen.withPasskey()).toBeNull()
  expect(screen.state.passkey).toBe('due')
  expect(askPasskey).not.toHaveBeenCalled()
  expect(unlock).not.toHaveBeenCalled()
  scope.stop()
})

it('drops both secrets if the week ends during the passkey prompt', async () => {
  const opened = vi.fn()
  const { screen, unlock, scope } = await setup(opened)
  const key = new Uint8Array([1])
  const lock = new Uint8Array([2])
  vi.mocked(askForBoth).mockResolvedValueOnce({ key, lock })
  const attempt = screen.withPasskey()
  expect(askForBoth).toHaveBeenCalledOnce()
  vi.mocked(Date.now).mockReturnValue(typedAt + week)
  expect(await attempt).toBeNull()
  expect(screen.state.passkey).toBe('due')
  expect(unlock).not.toHaveBeenCalled()
  expect(opened).not.toHaveBeenCalled()
  expect([
    ...key,
    ...lock,
  ]).toEqual([0, 0])
  scope.stop()
})

it('asks for the password only after the time that the user chose', async () => {
  const { screen, scope } = await setup()
  vi.mocked(askPasskey).mockResolvedValue('none')
  waits.password = Infinity
  vi.mocked(Date.now).mockReturnValue(typedAt + 100 * week)
  await screen.withPasskey()
  expect(askPasskey).toHaveBeenCalledOnce()
  expect(screen.state.passkey).toBe('ready')
  waits.password = week / 7
  await screen.withPasskey()
  expect(askPasskey).toHaveBeenCalledOnce()
  expect(screen.state.passkey).toBe('due')
  scope.stop()
})

it('follows a change of that time while the lock screen is open', async () => {
  const { screen, scope } = await setup()
  waits.password = week / 7
  await vi.waitFor(() => expect(screen.state.passkey).toBe('due'))
  waits.password = Infinity
  await vi.waitFor(() => expect(screen.state.passkey).toBe('ready'))
  scope.stop()
})
