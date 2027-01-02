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

let sealing: Sealing | null = null
/** What is saved for each vault, as far as this page knows: the device id and the token. */
const saved = new Map<number, string>()

export function sealLoginsWith(how: Sealing): void {
  sealing = how
}

export const accountKey = ({ type, id }: Account): string => `${type} ${id}`

function readLogin(plain: Bytes, account: Account): Login | null {
  try {
    const { account: whose, login } = JSON.parse(new TextDecoder().decode(plain)) as { account: string, login: Login }
    return whose === accountKey(account) && typeof login.token === 'string' && Number.isFinite(login.until)
      ? login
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

/** The one that lasts longest. Another page may have got it. */
export async function savedLogin(account: Account): Promise<Login | null> {
  const vaults = sealing?.vaults(account) ?? []
  if (!vaults.length)
    return null
  const values = await platform.local.get<Record<string, Bytes>>(vaults.map(({ number }) => loginName(number))).catch(() => ({} as Record<string, Bytes>))
  const found = await Promise.all(vaults.map(async ({ number, device }) => {
    const sealed = values[loginName(number)]
    const plain = sealed && await sealing!.open(number, sealed).catch(() => null)
    const login = plain && readLogin(plain, account)
    if (!login)
      return null
    saved.set(number, `${device} ${login.token}`)
    return login
  }))
  return found.reduce((best, login) => login && (!best || login.until > best.until)
    ? login
    : best, null)
}

/** `null`: deletes it. If it cannot be written, the user has to sign in again after the next lock. */
export async function saveLogin(account: Account, login: Login | null): Promise<void> {
  const vaults = sealing?.vaults(account) ?? []
  await Promise.all(vaults.map(async ({ number, device }) => {
    if (!login)
      return await forgetLogin(number)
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
      // Meanwhile sync can have been stopped here, or the vault deleted in another page.
      if (sealing!.isOver(number, account) || (await forgottenNumbers()).includes(number))
        await forgetLogin(number)
    }
  })).catch(() => {})
}

/** Of a vault that is not at Google or Microsoft any more, or is removed. Another page can have saved one. */
export async function forgetLogin(number: number): Promise<void> {
  saved.delete(number)
  await platform.local.remove(loginName(number)).catch(() => {})
}
