import type { Vaults } from './client'
import { effectScope, watch } from 'vue'

// For what a page has beside a vault and must not keep when it locks: a camera, a picture, an import.

type Views = Pick<Vaults, 'views'>

/**
 * Calls `run` when a vault that was open in this page no longer is, whatever locked it. At once, because a
 * frozen page may do nothing after the handler that locks. Until the signal, also if a component asked for it
 * that is gone before.
 */
export function onLock({ views }: Views, run: () => void, signal: AbortSignal): void {
  const scope = effectScope(true)
  const openNumbers = () => views.value.filter(({ open }) => open).map(({ number }) => number)
  scope.run(() => watch(openNumbers, (now, before) => {
    if (before.some(number => !now.includes(number)))
      run()
  }, { flush: 'sync' }))
  signal.addEventListener('abort', () => scope.stop())
}

/**
 * Its signal comes when this vault locks, and at once if it is not open. The page can also end it, for Stop or
 * when the user goes elsewhere.
 */
export function untilLocked(vaults: Views, number: number): AbortController {
  const stop = new AbortController()
  const check = () => {
    if (!vaults.views.value.some(view => view.number === number && view.open))
      stop.abort()
  }
  onLock(vaults, check, stop.signal)
  check()
  return stop
}
