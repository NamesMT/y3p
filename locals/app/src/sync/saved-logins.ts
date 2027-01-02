import type { Bytes } from '@y3p/core'
import type { Account } from './login'
import { platform } from '../platform'
import { forgottenNumbers, loginName } from '../vault/marks'

// On a website, `platform.session` ends with the page, and a lock loads the page again. So a login is also in
// `platform.local`, once for each open vault that uses it, and sealed with the key of that vault.

export interface Login {
  token: string
  until: number
  /** Gets another one without a window. Only from Microsoft, and for a day at most. */
  renewal?: string
}

export interface Sealing {
  /** The open vaults that use this account, with the id of this device in each. */
  vaults: (account: Account) => { number: number, device: string }[]
  /** Whether the vault uses it no more, or is not here any more. One that is only locked still does. */
  isOver: (number: number, account: Account) => boolean
  /** `null`: the vault is not open any more. */
  seal: (number: number, plain: Uint8Array) => Promise<Bytes | null>
  /** `null` also if it was sealed for another device id. */
  open: (number: number, sealed: Bytes) => Promise<Bytes | null>
}

/** In place of a login: without a question, the service gave none, or nothing came back in time. */
const ASKS = 'asks'

let sealing: Sealing | null = null
/** What is saved for each vault, as far as this page knows: the device id and the token. */
const saved = new Map<number, string>()

export function sealLoginsWith(how: Sealing): void {
  sealing = how
}

export const accountKey = ({ type, id }: Account): string => `${type} ${id}`

/** With the key of its account. */
function readLogin(plain: Bytes): { whose: string, login: Login } | null {
  try {
    const { account: whose, login } = JSON.parse(new TextDecoder().decode(plain)) as { account: string, login: Login }
    return typeof whose === 'string' && typeof login.token === 'string' && Number.isFinite(login.until)
      ? { whose, login }
      : null
  }
  // Of another version
  catch {
    return null
  }
  finally {
    plain.fill(0)
  }
}

type Values = Record<string, Bytes | typeof ASKS>

async function readValues(numbers: number[]): Promise<Values> {
  return await platform.local.get<Values>(numbers.map(loginName)).catch(() => ({}))
}

async function openLogin(number: number, value: Values[string] | undefined): Promise<ReturnType<typeof readLogin>> {
  const plain = value && value !== ASKS && await sealing!.open(number, value).catch(() => null)
  return plain
    ? readLogin(plain)
    : null
}

/** Whether a vault is open here that uses it. */
export function isNeeded(account: Account): boolean {
  return !!sealing?.vaults(account).length
}

/** The one that lasts longest. Another page may have got it. */
export async function savedLogin(account: Account): Promise<Login | null> {
  const vaults = sealing?.vaults(account) ?? []
  if (!vaults.length)
    return null
  const values = await readValues(vaults.map(({ number }) => number))
  const found = await Promise.all(vaults.map(async ({ number, device }) => {
    const found = await openLogin(number, values[loginName(number)])
    if (found?.whose !== accountKey(account))
      return null
    const { login } = found
    saved.set(number, `${device} ${login.token}`)
    return login
  }))
  return found.reduce((best, login) => login && (!best || login.until > best.until)
    ? login
    : best, null)
}

/** Meanwhile sync can have been stopped here, or the vault deleted in another page. */
async function forgetIfOver(number: number, account: Account): Promise<void> {
  if (sealing!.isOver(number, account) || (await forgottenNumbers()).includes(number))
    await forgetLogin(number)
}

/** `null`: deletes it, but not that the service wants to ask. If it cannot be written, the user has to sign in again after the next lock. */
export async function saveLogin(account: Account, login: Login | null): Promise<void> {
  const vaults = sealing?.vaults(account) ?? []
  const values = login
    ? {}
    : await readValues(vaults.map(({ number }) => number))
  await Promise.all(vaults.map(async ({ number, device }) => {
    if (!login) {
      return values[loginName(number)] === ASKS
        ? void saved.delete(number)
        : await forgetLogin(number)
    }
    const now = `${device} ${login.token}`
    if (saved.get(number) === now)
      return
    const sealed = await sealing!.seal(number, new TextEncoder().encode(JSON.stringify({
      account: accountKey(account),
      login,
    })))
    if (sealed) {
      await platform.local.set({ [loginName(number)]: sealed })
      saved.set(number, now)
      await forgetIfOver(number, account)
    }
  })).catch(() => {})
}

/** Under the lock for logins. */
export async function noteAsks(account: Account): Promise<void> {
  const numbers = (sealing?.vaults(account) ?? []).map(({ number }) => number)
  const values = await readValues(numbers)
  await Promise.all(numbers.map(async (number) => {
    // Another page can have moved the vault to another account.
    const found = await openLogin(number, values[loginName(number)])
    if (found && found.whose !== accountKey(account))
      return
    saved.delete(number)
    await platform.local.set({ [loginName(number)]: ASKS })
    await forgetIfOver(number, account)
  })).catch(() => {})
}
export async function wantsToAsk(account: Account): Promise<boolean> {
  const values = await readValues((sealing?.vaults(account) ?? []).map(({ number }) => number))
  return Object.values(values).includes(ASKS)
}

/** Of a vault that is not at Google or Microsoft any more, or is removed. Another page can have saved one. */
export async function forgetLogin(number: number): Promise<void> {
  saved.delete(number)
  await platform.local.remove(loginName(number)).catch(() => {})
}
