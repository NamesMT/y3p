import type { VaultView } from '@local/ui'
import type { Locked } from './useLocked'
import type { Problems } from './useProblems'
import type { Vaults } from './vault/client'
import { expect, it, vi } from 'vitest'
import { effectScope, ref } from 'vue'
import { useBackup } from './useBackup'
import { VaultError } from './vault/protocol'

vi.mock('@local/ui', () => ({
  toast: () => {},
}))
vi.stubGlobal('addEventListener', () => {})
vi.stubGlobal('removeEventListener', () => {})

it('drops the key for all entries if the export without encryption cannot be prepared, also after the user left', async () => {
  const views = ref([
    { number: 1, open: true } as VaultView,
  ])
  const { promise, reject } = Promise.withResolvers()
  let isHeld = false
  const vaults = {
    views,
    openAll: async () => {
      isHeld = true
      return { type: 'right' }
    },
    closeAll: async () => void (isHeld = false),
    run: vi.fn(() => promise),
  }
  const scope = effectScope(true)
  const backup = scope.run(() => useBackup(vaults as unknown as Vaults, {
    letGo() {},
  } as unknown as Locked, ref(views.value[0]!), {
    choice: ref(null),
    isStopped: ref(false),
  } as unknown as Problems, ref(false), () => {}))!
  backup.startPlain(1)
  const checking = backup.checkPlain('invented words', 'json')
  await vi.waitFor(() => expect(vaults.run).toHaveBeenCalled())
  backup.leave()
  isHeld = true
  reject(new VaultError('OutOfMemory'))
  await checking
  expect(isHeld).toBe(false)
  scope.stop()
})
