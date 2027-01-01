import type { Browser, Page } from '@local/browser-tests'
import type { OwnServer } from '@local/sync-lab/services'
import type { CborMap, Value } from '../../../tools/second-reader/src/cbor.ts'
import type { Version } from '../../../tools/second-reader/src/fields.ts'
import { randomBytes } from 'node:crypto'
import { launch } from '@local/browser-tests'
import { startServer } from '@local/sync-lab/services'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { readBody } from '../../../tools/second-reader/src/body.ts'
import { encode } from '../../../tools/second-reader/src/cbor.ts'
import { versionsOf } from '../../../tools/second-reader/src/fields.ts'
import { openFile, writeFile } from '../../../tools/second-reader/src/file.ts'
import { readKit } from '../../../tools/second-reader/src/kit.ts'
import { entryLock, openValue } from '../../../tools/second-reader/src/lock.ts'
import { openSlot, RECOVERY_SLOT } from '../../../tools/second-reader/src/slots.ts'
import { codeOf, lock, openApp, PASSWORD, unlock } from './vault-help'

// A vault in which a later version of y3p has put secrets that this one does not know: nothing that this app does may
// lose them, and it says where it has to leave them out. The second reader is that later version.

const NAME = 'With recovery codes'
const KNOWN = 'invented password'
/** The fields of the example in docs/vault-compatibility.md: secret codes, and which ones were used */
const [CODES, USED] = [18n, 258n]
const codes: Value = [
  [
    Uint8Array.of(1),
    'invented code one',
  ],
  [
    Uint8Array.of(2),
    'invented code two',
  ],
]

let server: OwnServer
let browsers: Browser[]
let laptop: Page
let desktop: Page
let kit: string
let home: number
let joined: number

beforeAll(async () => {
  server = await startServer()
  browsers = await Promise.all([1, 2].map(() => launch({
    extension: 'test',
    chrome: 'current',
    hosts: ['http://127.0.0.1/*'],
  })))
  const pages = await Promise.all(browsers.map(browser => openApp(browser)))
  laptop = pages[0]!
  desktop = pages[1]!
}, 600_000)
afterAll(async () => {
  await Promise.all([
    ...browsers?.map(browser => browser.close()) ?? [],
    server?.stop(),
  ])
})

/** What the later version reads in a file, with the kit alone */
function readLater(file: Uint8Array) {
  const recoveryCode = readKit(kit).key
  const { header, vaultKey, contents } = openFile(file, { recoveryCode })
  const slot = header.slotList.find(({ type }) => type === RECOVERY_SLOT)!
  const { lockKey } = openSlot(header.vaultId, slot, { recoveryCode })
  const body = readBody(contents, header.minReader, header.deviceId)
  const [id, entry] = (body.get(3n) as [Uint8Array, CborMap][]).find(([, entry]) =>
    ((entry.get(3n) as CborMap).get(1n) as Value[])[2] === NAME)!
  return {
    header,
    vaultKey,
    body,
    id,
    record: entry.get(3n) as CborMap,
    key: entryLock(lockKey, header.vaultId, id),
  }
}

/** The codes are all there and sealed, and so is which one was used. */
function expectAll(file: Uint8Array): void {
  const { header, record, key } = readLater(file)
  expect(header.minReader).toBe(1)
  const versions: Version[] = versionsOf(record, CODES)
  expect(versions).toHaveLength(1)
  expect(versions[0]![1]).toBeInstanceOf(Uint8Array)
  expect(openValue(key, CODES, versions[0]![1])).toEqual(codes)
  expect((record.get(USED) as Value[])[1]).toEqual([
    [
      Uint8Array.of(1),
      expect.anything(),
      1n,
    ],
  ])
}

async function makeVault(): Promise<Uint8Array> {
  const core = await loadCore()
  const { vault, kit: made } = core.createVault({
    password: toUtf8(PASSWORD),
    setting: 'standard',
    vaultName: 'Home',
    deviceName: 'Newer y3p',
    kit: 'normal',
    clock: { storageMs: null, jumpedMs: 0n },
  })
  kit = made!.code
  vault.addEntry('password', [
    { type: 'name', value: NAME },
    {
      type: 'password',
      value: toUtf8(KNOWN),
    },
  ])
  const { header, vaultKey, body, record } = readLater(vault.seal(null).file)
  const stamp = (record.get(1n) as Value[])[1]!
  record.set(CODES, [
    1n,
    [],
    [
      [stamp, codes, []],
    ],
  ])
  record.set(USED, [
    3n,
    [
      [
        Uint8Array.of(1),
        stamp,
        1n,
      ],
    ],
  ])
  return writeFile({
    ...header,
    fileSalt: randomBytes(32),
    nonce: randomBytes(24),
  }, vaultKey, encode(body))
}

async function restore(page: Page, file: Uint8Array): Promise<number> {
  return await page.eval(async (file, kit, password) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(kit),
    })
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    return (await preview.restore('Laptop', modules.toUtf8(password))).number
  }, file.toBase64(), kit, PASSWORD)
}

async function exported(page: Page, number: number): Promise<Uint8Array> {
  return Uint8Array.fromBase64(await page.eval(async (number) => {
    const exported = await vaults.run(number, 'startExport', vaults.kit(number).value!.id)
    const file = exported.file.toBase64()
    await vaults.run(number, 'finishExport', exported)
    return file
  }, number))
}

const entry = (page: Page, number: number) => page.eval(number => vaults.entries(number).value.map(({ id, name, locked }) => ({ id, name, locked }))[0], number)

it('keeps them through a restore, the extra lock and a lock of the vault', async () => {
  home = await restore(laptop, await makeVault())
  const { id } = (await entry(laptop, home))!
  await laptop.eval(async (number, id, password) => {
    await vaults.openEntry(number, id, {
      password: modules.toUtf8(password),
    })
    await vaults.run(number, 'lockEntry', id)
    await vaults.closeEntry(number, id)
  }, home, id, PASSWORD)
  await lock(laptop, home)
  expect(await unlock(laptop, home)).toEqual({ type: 'open' })
  expect(await entry(laptop, home)).toMatchObject({ name: NAME, locked: true })
  expectAll(await exported(laptop, home))
})

it('keeps them on another computer, and after a change there', async () => {
  const invite = await server.invite()
  expect(await laptop.eval((number, address, invite, password) => vaults.connect(number, {
    type: 'server',
    address,
    invite,
  }, 'first', {
    password: modules.toUtf8(password),
  }), home, server.address, invite, PASSWORD)).toMatchObject({ type: 'synced', isUploaded: true })
  const made = await laptop.eval((number, password) => vaults.pairing(number, {
    password: modules.toUtf8(password),
  }), home, PASSWORD)
  if (made.type !== 'code')
    throw new Error(made.type)
  joined = await desktop.eval(async (code, password, master) => {
    const joining = await vaults.prepareJoin({
      type: 'pairing',
      code: modules.toUtf8(code),
      password: modules.toUtf8(password),
    })
    const result = await joining.join({
      password: modules.toUtf8(master),
    }, 'Desktop')
    if (result.type !== 'joined')
      throw new Error(result.type)
    return result.number
  }, made.code, made.password, PASSWORD)
  const { id } = (await entry(desktop, joined))!
  await desktop.eval(async (number, id) => {
    const form = {
      draft: 'account',
      entry: id,
      kind: 'password',
      changes: { account: 'alex' },
      start: (await vaults.run(number, 'startForm', id)).start,
    } as const
    await vaults.run(number, 'putDraft', form)
    const answer = await vaults.run(number, 'saveForm', form)
    if (answer?.type !== 'saved')
      throw new Error(answer?.type)
  }, joined, id)
  expectAll(await exported(desktop, joined))
  await expect.poll(() => laptop.eval(number => vaults.entries(number).value[0]?.account, home), { timeout: 10_000 }).toBe('alex')
  expectAll(await exported(laptop, home))
})

it('says that a plain export and a new vault lack them, and changes nothing here', async () => {
  const { parts, complete } = await desktop.eval(async (number, password) => {
    await vaults.openAll(number, {
      password: modules.toUtf8(password),
    })
    const parts = await vaults.run(number, 'plainParts', 'json')
    const file = await vaults.run(number, 'plainFile', 'json')
    return { parts, complete: JSON.parse(new TextDecoder().decode(file)).complete as boolean }
  }, joined, PASSWORD)
  expect(parts.leftOut).toEqual([NAME])
  expect(complete).toBe(false)
  const copied = await desktop.eval(async (number, password) => {
    const { copied, refused } = await vaults.copyToNewVault(number, {
      name: 'New',
      device: 'Desktop',
      password: modules.toUtf8(password),
      withTrash: false,
    })
    return {
      copied,
      refused: refused.map(({ name }) => name),
    }
  }, joined, 'five fresh words for this')
  expect(copied).toEqual({
    copied: 0,
    refused: [NAME],
  })
  expectAll(await exported(desktop, joined))
})

it('keeps them when a backup with the extra lock is restored', async () => {
  const file = await exported(desktop, joined)
  await laptop.eval(async (number) => {
    await vaults.removeVault(number)
    await vaults.deleteForGood(number)
  }, home)
  home = await restore(laptop, file)
  expect(await entry(laptop, home)).toMatchObject({ name: NAME, locked: true })
  expectAll(await exported(laptop, home))
  // What this version knows still opens as before, with the key and only with it.
  const { id } = (await entry(laptop, home))!
  expect(await codeOf(laptop.eval((number, id) => vaults.run(number, 'secret', id, 'password'), home, id))).toBe('Locked')
  expect(await laptop.eval(async (number, id, password) => {
    await vaults.openEntry(number, id, {
      password: modules.toUtf8(password),
    })
    const found = await vaults.run(number, 'secret', id, 'password')
    await vaults.closeEntry(number, id)
    return found
  }, home, id, PASSWORD)).toEqual({ text: KNOWN })
})
