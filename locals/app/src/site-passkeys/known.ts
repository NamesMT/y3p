import { readSettings, writeSettings } from '../settings'
import { markedNumbers } from '../vault/marks'

// Whether a vault has passkeys for websites, known also while it is locked. Only this yes or no, and only on this device: with it,
// y3p asks to unlock when a website wants a passkey, and otherwise leaves that to the browser.

/** After each change of an open vault, and after it was opened. It writes only if that is new. */
export async function keepHasSitePasskeys(number: number, has: boolean): Promise<void> {
  if ((await readSettings(number)).hasSitePasskeys !== has)
    await writeSettings(number, now => ({ ...now, hasSitePasskeys: has }))
}

/** The numbers of the vaults on this device that are known to have some */
export async function withSitePasskeys(): Promise<number[]> {
  const numbers = await markedNumbers()
  const settings = await Promise.all(numbers.map(readSettings))
  return numbers.filter((_, index) => settings[index]!.hasSitePasskeys)
}
