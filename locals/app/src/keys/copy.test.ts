import type { Core, Vault } from '@y3p/core'
import { Buffer } from 'node:buffer'
import { loadCore, toUtf8 } from '@y3p/core'
import { beforeAll, expect, it } from 'vitest'
import { forge } from '../../../../packages/core/src/testing'
import { withLaterPassword, withUnknown } from '../backup/testing'
import { codeOf } from '../vault/protocol'
import { CLOCK } from '../vault/unlock'
import { copyVault } from './copy'

let core: Core
beforeAll(async () => void (core = await loadCore()))

function options() {
  return {
    name: 'New',
    device: 'Laptop',
    password: toUtf8('the next invented words'),
    withTrash: true,
  }
}

function restore(file: Uint8Array, key: Uint8Array): Vault {
  return core.restoreBackup({
    file,
    credential: { type: 'sessionKey', key },
    deviceName: '',
    clock: CLOCK,
  }).vault
}

function oldVault() {
  const { vault } = core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Old',
    deviceName: 'Laptop',
    kit: null,
    clock: CLOCK,
  })
  const [unknown] = ['Of a later version', 'Known'].map(value => vault.addEntry('password', [
    { type: 'name', value },
  ]))
  return { vault, unknown: unknown!, file: vault.seal(null).file }
}

it('copies the rest and names an entry of an unknown type', () => {
  const { vault, unknown, file } = oldVault()
  const changed = forge(file, vault.sessionKey(), new DataView(file.buffer, file.byteOffset).getUint16(39), (plain) => {
    // After the id: the start of the map, the key 1, and the type.
    const at = Buffer.from(plain).indexOf(unknown) + unknown.length
    expect([
      ...plain.subarray(at + 1, at + 3),
    ]).toEqual([1, 2])
    plain[at + 2] = 9
  })
  const { vault: copy, ...copied } = copyVault(core, {
    file: changed,
    secretKey: vault.secretKey(),
  }, restore(changed, vault.sessionKey()), options())
  expect(copied).toEqual({
    copied: 1,
    refused: [
      expect.objectContaining({
        id: unknown.toHex(),
        kind: null,
      }),
    ],
    conflicts: [],
    hasUnknown: false,
  })
  expect(copy.list().map(({ name }) => name)).toEqual(['Known'])
  expect(copy.sessionKey()).not.toEqual(vault.sessionKey())
  expect(copy.secretKey()).not.toEqual(vault.secretKey())
  expect(copy.kit()).toBe(null)
})

it('refuses the password of the old vault, and copies an empty one', () => {
  const { vault, file } = oldVault()
  const again = () => copyVault(core, {
    file,
    secretKey: vault.secretKey(),
  }, vault, {
    ...options(),
    password: toUtf8('invented words'),
  })
  expect(codeOfRun(again)).toBe('OldPassword')
  const empty = core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Empty',
    deviceName: 'Laptop',
    kit: null,
    clock: CLOCK,
  }).vault
  expect(copyVault(core, {
    file: empty.seal(null).file,
    secretKey: empty.secretKey(),
  }, empty, options()).copied).toBe(0)
})

it('says that something belongs to no entry and was not copied', () => {
  const { vault, file } = oldVault()
  const key = vault.sessionKey()
  const changed = withUnknown(file, key)
  const old = {
    file: changed,
    secretKey: vault.secretKey(),
  }
  const opened = core.openBackup({
    file: changed,
    credential: { type: 'sessionKey', key },
  })
  for (const source of [
    restore(changed, key),
    opened,
  ])
    expect(copyVault(core, old, source, options())).toMatchObject({ copied: 2, refused: [], hasUnknown: true })
})

it('copies a vault whose password a later version changed', () => {
  const { vault, file } = oldVault()
  const source = withLaterPassword(core, file, vault.sessionKey())
  expect(copyVault(core, {
    file: source.seal(null).file,
    secretKey: source.secretKey(),
  }, source, options()).copied).toBe(2)
})

function codeOfRun(run: () => unknown): string {
  try {
    run()
    return 'nothing'
  }
  catch (error) {
    return codeOf(error)
  }
}
