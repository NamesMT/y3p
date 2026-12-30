import { platform } from '../platform'
import { isCloud, LOGINS } from './names'

const LOCK = 'permissions'

/**
 * Asks, so only in the click itself, and keeps the host until `run` has saved a vault that uses it. `null`: not allowed,
 * or another page gave the host back meanwhile.
 */
export async function withPermission<T>(address: string, run: () => Promise<T>): Promise<T | null> {
  const release = isCloud(address)
    ? platform.signIn.prepare?.()
    : undefined
  const asked = platform.permissions.ask(address).catch(() => false)
  return await navigator.locks.request(LOCK, { mode: 'shared' }, async () => await asked && await platform.permissions.has(address)
    ? await run()
    : null).finally(release)
}

/** Gives back what no vault uses any more, unless somebody is just connecting one. The next time does it then. */
export async function releasePermissions(used: () => Promise<string[] | null>): Promise<void> {
  await navigator.locks.request(LOCK, { ifAvailable: true }, async (lock) => {
    const addresses = lock && await used()
    if (!addresses)
      return
    if (!addresses.some(isCloud))
      await platform.session.remove(LOGINS)
    await platform.permissions.keep(addresses)
  })
}
