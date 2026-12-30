import type { Core, KitKind, Vault } from '@y3p/core'
import type { Typed } from '../vault/protocol'
import type { S3Settings } from './s3'
import { Buffer } from 'node:buffer'
import { FakeS3 } from '@local/sync-lab/fake-s3'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { ownerOf } from '../store/testing'
import { codeOf } from '../vault/protocol'
import { CLOCK } from '../vault/unlock'
import { Joining, UnreadFile } from './join'

let core: Core
let s3: FakeS3
let settings: S3Settings
beforeEach(async () => {
  core = await loadCore()
  s3 = await FakeS3.start()
  settings = {
    address: s3.address,
    region: 'garage',
    bucket: 'vaults',
    folder: 'y3p',
    keyId: 'key',
    secret: 'invented',
    pathStyle: true,
  }
})
afterEach(() => s3.stop())

function words(text = 'invented words') {
  return {
    password: toUtf8(text),
  }
}
const nameOf = (vault: Vault, device = vault.device().toHex()) => `y3p/${vault.id().toHex()}/devices/${device}.y3p`

/** A vault with one entry, and its file in the storage. */
async function stored(name: string, kind: KitKind | null = null) {
  const { vault, kit } = core.createVault({
    ...words(),
    setting: 'lowMemory',
    vaultName: name,
    deviceName: 'First',
    kit: kind,
    clock: CLOCK,
  })
  vault.addEntry('password', [
    { type: 'name', value: name },
  ])
  // As after a sync: only then the vault gives a pairing code.
  const saved = vault.seal(null)
  vault.confirmSaved(saved)
  const check = vault.checkBeforeUpload(null)
  const start = vault.uploadStarted(saved, (check as Extract<typeof check, { type: 'continue' }>).ready)
  if (start.type !== 'upload')
    throw new Error(start.type)
  vault.uploadFinished({ ...saved, state: start.state }, start.upload)
  const { file } = saved
  s3.objects.set(nameOf(vault), Buffer.from(file))
  return { vault, file, kit }
}
const namesOf = (vault: Vault) => vault.list().map(({ name }) => name)

it('joins with a pairing code, also after a wrong master password', async () => {
  const { vault, file } = await stored('Home')
  const { code, password } = vault.pairing(ownerOf(vault), file, { type: 's3', ...settings })
  const joining = new Joining(core, {
    type: 'pairing',
    code: toUtf8(code),
    password: toUtf8(password),
  })
  expect(joining.preview).toEqual({
    storage: 's3',
    account: null,
    address: `${s3.address}/vaults`,
    vault: vault.id().toHex(),
  })
  expect(await joining.join(words('others'), 'Second').catch(codeOf)).toBe('WrongCredential')
  const joined = await joining.join(words(), 'Second')
  expect(namesOf(joined.vault)).toEqual(['Home'])
  expect(joined.reports).toEqual([])
  expect(joined.place).toEqual({ type: 's3', settings, conditions: true })
  expect(joined.vault.device().toHex()).not.toBe(vault.device().toHex())
  expect(joined.secretKey.toHex()).toBe(vault.secretKey().toHex())
})

it.each([
  [0, 'fine'],
  [-3, 'wrong'],
  [3, 'wrong'],
])('looks at the clock with the time of the storage: %i days ahead', async (days, clock) => {
  const { kit } = await stored('Home', 'normal')
  s3.lie = (_, response) => {
    response.setHeader('date', new Date(Date.now() + days * 24 * 3_600_000).toUTCString())
    return false
  }
  const { vault } = await new Joining(core, { type: 's3', settings }).join({
    kit: toUtf8(kit!.code),
  }, 'Second')
  expect(vault.clock()).toBe(clock)
})

it('finds the vault that a kit opens', async () => {
  await stored('Other')
  const { vault, kit } = await stored('Home', 'normal')
  await stored('One more')
  const joining = new Joining(core, { type: 's3', settings })
  expect(joining.preview.vault).toBe(null)
  const joined = await joining.join({
    kit: toUtf8(kit!.code),
  }, 'Second')
  expect(joined.vault.id().toHex()).toBe(vault.id().toHex())
  expect(namesOf(joined.vault)).toEqual(['Home'])
})

it('says what is wrong with the kit, whatever is beside the vault', async () => {
  const { vault, kit } = await stored('Home', 'strict')
  // Each comes before and after it, whichever id the vault has.
  const [before, after] = ['00', 'ff'].map(byte => `y3p/${byte.repeat(16)}`) as [string, string]
  const code = toUtf8(kit!.code)
  const join = (typed: Typed) => new Joining(core, { type: 's3', settings }).join(typed, 'Second').then(({ vault }) => namesOf(vault), codeOf)
  // Google Drive and OneDrive keep the folder of a vault whose files were deleted.
  for (const folder of [before, after])
    s3.objects.set(`${folder}/objects/1`, Buffer.from('later'))
  expect(await join({ kit: code })).toBe('InvalidValue')
  expect(await join({
    kit: code,
    ...words('others'),
  })).toBe('WrongCredential')
  expect(await join({
    kit: code,
    ...words(),
  })).toEqual(['Home'])

  // One that cannot be read may be the one of the kit.
  for (const folder of [before, after])
    s3.objects.set(`${folder}/devices/00000000000000aa.y3p`, Buffer.alloc(5 * 1024 * 1024))
  const joining = new Joining(core, { type: 's3', settings })
  await expect(joining.join({
    kit: code,
    ...words('others'),
  }, 'Second')).rejects.toBeInstanceOf(UnreadFile)
  expect(await join({
    kit: code,
    ...words(),
  })).toEqual(['Home'])

  // What is wrong with the whole storage is said at once.
  s3.requests.length = 0
  s3.lie = ({ query }, response) => {
    if (!query.get('prefix')?.endsWith('devices/'))
      return false
    response.writeHead(503).end()
    return true
  }
  expect(await join({
    kit: code,
    ...words(),
  })).toBe('busy')
  expect(s3.requests.filter(({ query }) => query.get('prefix')?.endsWith('devices/'))).toHaveLength(1)
  expect(vault.name()).toBe('Home')
})

it('needs a kit without a pairing code', async () => {
  await stored('Home')
  const joining = new Joining(core, { type: 's3', settings })
  expect(await joining.join(words(), 'Second').catch(codeOf)).toBe('KitRequired')
})

it('stops and says which file it cannot read', async () => {
  const { vault, kit } = await stored('Home', 'normal')
  const other = '00000000000000aa'
  s3.objects.set(nameOf(vault, other), Buffer.alloc(5 * 1024 * 1024))
  const joining = new Joining(core, { type: 's3', settings })
  const error = await joining.join({
    kit: toUtf8(kit!.code),
  }, 'Second').catch(error => error)
  expect(error).toBeInstanceOf(UnreadFile)
  expect(error.device).toBe(other)
  // A later version may allow more.
  s3.objects.set(nameOf(vault, other), Buffer.concat([
    Buffer.from('Y3PV'),
    Buffer.alloc(5 * 1024 * 1024),
  ]))
  expect(await joining.join({
    kit: toUtf8(kit!.code),
  }, 'Second').catch(codeOf)).toBe('NeedsNewerVersion')
  // Once that is gone
  s3.objects.delete(nameOf(vault, other))
  expect(namesOf((await joining.join({
    kit: toUtf8(kit!.code),
  }, 'Second')).vault)).toEqual(['Home'])
})

it('does not join a vault of too many devices, or an empty place', async () => {
  const empty = new Joining(core, { type: 's3', settings })
  expect(await empty.join({
    kit: toUtf8('any'),
  }, 'Second').catch(codeOf)).toBe('gone')
  const { vault, file, kit } = await stored('Home', 'normal')
  for (let i = 0; i < 64; i++)
    s3.objects.set(nameOf(vault, i.toString(16).padStart(16, '0')), Buffer.from(file))
  const joining = new Joining(core, { type: 's3', settings })
  expect(await joining.join({
    kit: toUtf8(kit!.code),
  }, 'Second').catch(codeOf)).toBe('tooLarge')
})
