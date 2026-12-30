import type { Page } from '@local/browser-tests'
import type { Core, Vault } from '@y3p/core'
import { loadCore, toUtf8 } from '@y3p/core'
import { vi } from 'vitest'
import { PASSWORD } from './vault-help'

// A vault with a past, which no test can wait for: old entries in the trash, versions, and a conflict. It is made
// here with another date, and comes into the browser as a backup. All names and secrets are invented.

const DAY = 86_400_000
const CLOCK = { storageMs: null, jumpedMs: 0n }

export const SECRETS = {
  left: 'invented left value',
  right: 'invented right value',
  first: 'invented first value',
  second: 'invented second value',
  now: 'invented third value',
}

export interface Backup { file: string, kit: string }

function addPassword(vault: Vault, name: string, secret: string): Uint8Array {
  return vault.addEntry('password', [
    { type: 'name', value: name },
    {
      type: 'password',
      value: toUtf8(secret),
    },
  ])
}
function setPassword(vault: Vault, id: Uint8Array, secret: string) {
  return vault.edit(id, [
    {
      type: 'password',
      value: toUtf8(secret),
    },
  ])
}
function fork(core: Core, vault: Vault, name: string): Vault {
  return core.restoreBackup({
    file: vault.seal(null).file,
    credential: {
      type: 'sessionKey',
      key: vault.sessionKey(),
    },
    deviceName: name,
    clock: CLOCK,
  }).vault
}

/**
 * `ahead`: the last device had a clock that was so many days ahead. `changes`: how often the other side of the
 * conflict was changed after `SECRETS.left`, which is the older one.
 */
export async function backupWithPast(ahead = 0, changes = 1): Promise<Backup> {
  const core = await loadCore()
  const now = Date.now()
  vi.useFakeTimers({
    toFake: ['Date'],
  })
  const daysAgo = (days: number) => void vi.setSystemTime(now - days * DAY)
  try {
    daysAgo(50)
    const { vault, kit } = core.createVault({
      password: toUtf8(PASSWORD),
      setting: 'lowMemory',
      vaultName: 'Home',
      deviceName: 'Laptop',
      kit: 'normal',
      clock: CLOCK,
    })
    vault.addEntry('code', [
      { type: 'name', value: 'GitHub' },
      {
        type: 'otp',
        secret: new Uint8Array(20).fill(7),
        algorithm: 'sha1',
        digits: 6,
        period: 30,
      },
    ])
    const mail = addPassword(vault, 'Mail', SECRETS.first)
    const bank = addPassword(vault, 'Bank', 'invented bank value')
    const [shop, forum] = ['Old shop', 'Old forum'].map(name => addPassword(vault, name, 'invented old value'))
    daysAgo(40)
    vault.trash(shop!)
    setPassword(vault, mail, SECRETS.second)
    daysAgo(5)
    vault.trash(forum!)
    setPassword(vault, mail, SECRETS.now)

    const phone = fork(core, vault, 'Phone')
    const tablet = fork(core, vault, 'Tablet')
    daysAgo(3)
    setPassword(phone, bank, SECRETS.left)
    daysAgo(2)
    for (let more = 1; more < changes; more++)
      setPassword(tablet, bank, `${SECRETS.right} ${more}`)
    setPassword(tablet, bank, SECRETS.right)
    daysAgo(-ahead)
    phone.finishRound(phone.prepareRound([
      {
        device: tablet.device(),
        bytes: tablet.seal(null).file,
      },
    ], null), null)
    return {
      file: phone.seal(null).file.toBase64(),
      kit: kit!.code,
    }
  }
  finally {
    vi.useRealTimers()
  }
}

/** In a page of the tests. Its password is `PASSWORD` then. */
export async function restore(page: Page, { file, kit }: Backup): Promise<number> {
  return await page.eval(async (file, kit, password) => {
    const result = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(kit),
    })
    if (result.type !== 'restore')
      throw new Error(result.type)
    return (await result.restore('Desk', modules.toUtf8(password))).number
  }, file, kit, PASSWORD)
}
