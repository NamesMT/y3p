import type { ToastAction } from '@local/ui'
import type { Vaults } from './vault/client'
import { toast, vaultName } from '@local/ui'
import { watch } from 'vue'

/** For a text with something of these vaults in it: it goes when one of them locks. */
export function toastOf(vaults: Pick<Vaults, 'views'>, numbers: number[], text: string, action?: ToastAction): void {
  const isOpen = () => numbers.every(number => vaults.views.value.some(view => view.number === number && view.open))
  if (!isOpen())
    return
  const takeAway = toast(text, action)
  const stop = watch(isOpen, () => {
    takeAway()
    stop()
  }, { flush: 'sync' })
  // By then it is gone by itself.
  setTimeout(stop, 60_000)
}

/** For a text with the name of a vault that may be locked by now. Then it has the number instead. */
export function toastNamed(vaults: Pick<Vaults, 'views'>, number: number, text: (name: string) => string): void {
  const view = vaults.views.value.find(view => view.number === number)
  const says = text(vaultName(view ?? { number, name: null }))
  if (view?.open)
    toastOf(vaults, [number], says)
  else
    toast(says)
}
