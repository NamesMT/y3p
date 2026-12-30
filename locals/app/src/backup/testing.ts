import type { Core, Vault } from '@y3p/core'
import { toUtf8 } from '@y3p/core'
import { forge } from '../../../../packages/core/src/testing'
import { codeOf } from '../vault/protocol'
import { CLOCK } from '../vault/unlock'

/** The same vault on another device, after a later version changed the password there. */
export function withLaterPassword(core: Core, saved: Uint8Array, key: Uint8Array): Vault {
  // The setting of Argon2id in the first slot, which is that of the password: see section 4 of `spec/format.md`.
  const file = forge(saved, key, 1, undefined, header => void (header[138] = 9))
  return core.restoreBackup({
    file,
    credential: { type: 'sessionKey', key },
    deviceName: 'Phone',
    clock: CLOCK,
  }).vault
}

function notes(length: number) {
  return [
    {
      type: 'notes' as const,
      value: new Uint8Array(length).fill(97),
    },
  ]
}

/** The file with a collection of a later version, which this one keeps but does not know. */
export function withUnknown(file: Uint8Array, key: Uint8Array): Uint8Array<ArrayBuffer> {
  return forge(file, key, 1, (plain) => {
    const view = new DataView(plain.buffer, plain.byteOffset)
    const length = view.getUint32(0)
    // One more key in the map: 16, with one item that has no fields. The zeros after it have room.
    plain[4]!++
    const added = [0x10, 0x81, 0x82, 0x41, 1, 0xA0]
    plain.set(added, 4 + length)
    view.setUint32(0, length + added.length)
  })
}

function fits(vault: Vault): boolean {
  try {
    vault.seal(null)
    return true
  }
  catch (error) {
    if (codeOf(error) !== 'TooLarge')
      throw error
    return false
  }
}

/** A vault with a normal kit, and with no room for another byte. */
export function fullVault(core: Core, password: string, fill: (vault: Vault) => void) {
  const { vault, kit } = core.createVault({
    password: toUtf8(password),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: 'normal',
    clock: CLOCK,
  })
  fill(vault)
  const large = 65_536
  let last
  do
    last = vault.addEntry('password', notes(large))
  // Before that, it can't be full.
  while (vault.list().length < 250 || fits(vault))
  let [most, tooMany] = [0, large]
  const resize = (length: number) => {
    vault.edit(last, notes(length))
    vault.clearHistory(last, 'notes')
  }
  while (tooMany - most > 1) {
    const length = (most + tooMany) >> 1
    resize(length)
    if (fits(vault))
      most = length
    else
      tooMany = length
  }
  resize(most)
  return { vault, code: kit!.code, file: vault.seal(null).file }
}
