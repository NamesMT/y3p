import type { VaultView } from '@local/ui'
import { expect, it } from 'vitest'
import { effectScope, shallowRef } from 'vue'
import { onLock, untilLocked } from './locked'

/** The vaults of a page, of which these are open. */
function vaultsWith(...open: number[]) {
  const viewsOf = (open: number[]) => [1, 2, 3].map(number => ({
    number,
    open: open.includes(number),
  }) as VaultView)
  const views = shallowRef(viewsOf(open))
  return {
    views,
    open: (...open: number[]) => void (views.value = viewsOf(open)),
  }
}

it('aborts at once when this vault locks, not with another one', () => {
  const vaults = vaultsWith(1, 2)
  const { signal } = untilLocked(vaults, 1)
  vaults.open(1)
  vaults.open(1, 3)
  expect(signal.aborted).toBe(false)
  vaults.open(3)
  expect(signal.aborted).toBe(true)
})

it('is over from the start if the vault is not open', () => {
  expect(untilLocked(vaultsWith(2), 1).signal.aborted).toBe(true)
})

it('still aborts when the component that asked for it is gone', () => {
  const vaults = vaultsWith(1)
  const scope = effectScope()
  const { signal } = scope.run(() => untilLocked(vaults, 1))!
  scope.stop()
  vaults.open()
  expect(signal.aborted).toBe(true)
})

it('calls for each time that any vault locks, until the signal', () => {
  const vaults = vaultsWith(1, 2)
  const stop = new AbortController()
  let count = 0
  onLock(vaults, () => count++, stop.signal)
  vaults.open(1, 2, 3)
  expect(count).toBe(0)
  vaults.open(1, 3)
  expect(count).toBe(1)
  // One opens as another one locks.
  vaults.open(2, 3)
  expect(count).toBe(2)
  stop.abort()
  vaults.open()
  expect(count).toBe(2)
})
