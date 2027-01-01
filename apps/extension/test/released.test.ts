import type { Browser, Page } from '@local/browser-tests'
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { launch } from '@local/browser-tests'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { codeOf, create, lock, openApp, PASSWORD, problems, unlock } from './vault-help'

// What each release wrote has to open in every later one: its storage, its backups and its kits. Each file in
// `released` was made by the code of that release and is never changed or made again. `Y3P_RELEASED=<version>` makes the
// file of a new one, once, right before it: see `packages/README.md`. All names, passwords and secrets are invented.

const FOLDER = path.join(import.meta.dirname, 'released')

interface Made {
  kit: { kind: 'normal' | 'strict', code: string }
  /** In base64 */
  backup: string
  /** The export without encryption */
  entries: unknown
}
interface Released {
  password: string
  /** All that the browser had of both vaults. Bytes are `{ bytes: <base64> }`. */
  storage: unknown
  vaults: Made[]
  draft: { name: string, secret: string }
  /** Where the first vault syncs. Nothing answers there any more. */
  server: string
  /** What the passkey gives that unlocks the first vault, in base64 */
  passkey: { key: string, lock: string }
}

/** Everything in the database, the private files and `chrome.storage.local`, as it is. Nothing of y3p reads it. */
function takeStorage(page: Page): Promise<unknown> {
  return page.eval(async () => {
    const plain = (value: unknown): unknown => {
      if (value instanceof Uint8Array) {
        return {
          bytes: value.toBase64(),
        }
      }
      if (Array.isArray(value))
        return value.map(plain)
      return value && typeof value === 'object'
        ? Object.fromEntries(Object.entries(value).map(([key, value]) => [
            key,
            plain(value),
          ]))
        : value
    }
    const answer = <T>(request: IDBRequest<T>) => new Promise<T>((resolve, reject) => {
      request.onsuccess = () => resolve(request.result)
      request.onerror = () => reject(request.error)
    })
    const db = await answer(indexedDB.open('y3p'))
    const stores: Record<string, unknown> = {}
    for (const name of db.objectStoreNames) {
      const store = db.transaction(name).objectStore(name)
      const [keys, values] = await Promise.all([
        answer(store.getAllKeys()),
        answer(store.getAll()),
      ])
      stores[name] = keys.map((key, at) => [
        key,
        plain(values[at]),
      ])
    }
    const { version } = db
    db.close()
    const files: Record<string, string> = {}
    for await (const [name, handle] of (await navigator.storage.getDirectory()).entries())
      files[name] = new Uint8Array(await (await (handle as FileSystemFileHandle).getFile()).arrayBuffer()).toBase64()
    return {
      version,
      stores,
      files,
      local: plain(await chrome.storage.local.get(null)),
    }
  })
}

/** Before any page of y3p is open there. Without the database, only the second copies are left. */
function putStorage(page: Page, storage: unknown, hasDatabase = true): Promise<void> {
  return page.eval(async (given, hasDatabase) => {
    const { version, stores, files, local } = given as {
      version: number
      stores: Record<string, [IDBValidKey, unknown][]>
      files: Record<string, string>
      local: unknown
    }
    const real = (value: unknown): unknown => {
      if (Array.isArray(value))
        return value.map(real)
      if (!value || typeof value !== 'object')
        return value
      const { bytes, ...rest } = value as { bytes?: unknown }
      return typeof bytes === 'string' && !Object.keys(rest).length
        ? Uint8Array.fromBase64(bytes)
        : Object.fromEntries(Object.entries(value).map(([key, value]) => [
            key,
            real(value),
          ]))
    }
    await new Promise<void>((resolve, reject) => {
      const request = indexedDB.open('y3p', version)
      request.onerror = () => reject(request.error)
      request.onupgradeneeded = () => {
        for (const [name, rows] of Object.entries(stores)) {
          const store = request.result.createObjectStore(name)
          if (hasDatabase)
            rows.forEach(([key, value]) => store.put(real(value), key))
        }
      }
      request.onsuccess = () => {
        request.result.close()
        resolve()
      }
    })
    const folder = await navigator.storage.getDirectory()
    for (const [name, bytes] of Object.entries(files)) {
      const writer = await (await folder.getFileHandle(name, { create: true })).createWritable()
      await writer.write(Uint8Array.fromBase64(bytes))
      await writer.close()
    }
    await chrome.storage.local.set(real(local) as object)
  }, storage, hasDatabase)
}

/** Every secret that is in the vault, also the earlier ones, and those with the extra lock. */
async function entriesOf(page: Page, number: number, password = PASSWORD): Promise<unknown> {
  const text = await page.eval(async (number, password) => {
    await vaults.openAll(number, {
      password: modules.toUtf8(password),
    }, true)
    return new TextDecoder().decode(await vaults.run(number, 'plainFile', 'json'))
  }, number, password)
  const { exportedAt, ...rest } = JSON.parse(text)
  return rest
}

/** With what the export of a later version says of every entry */
function asNow(file: unknown) {
  return {
    ...file as object,
    entries: (file as { entries: object[] }).entries.map(entry => ({ recoveryCodes: null, earlierRecoveryCodes: [], ...entry })),
  }
}

/** The export does not say that an entry has the extra lock. `entriesOf` has to come after this: it holds the keys. */
async function hasLock(page: Page, number: number): Promise<void> {
  const locked = await page.eval(number => vaults.entries(number).value.filter(({ locked }) => locked).map(({ id, name }) => ({ id, name })), number)
  expect(locked.map(({ name }) => name)).toEqual(['Bank'])
  expect(await codeOf(page.eval((number, id) => vaults.run(number, 'secret', id, 'password'), number, locked[0]!.id))).toBe('Locked')
}

/** One with everything that an entry can have. */
async function fill(page: Page, number: number): Promise<void> {
  await page.eval(async (number, password) => {
    const text = modules.toUtf8
    await vaults.run(number, 'addEntries', [
      {
        kind: 'code',
        edits: [
          { type: 'name', value: 'GitHub' },
          { type: 'account', value: 'alex' },
          {
            type: 'otp',
            secret: new Uint8Array(32).fill(7),
            algorithm: 'sha256',
            digits: 8,
            period: 60,
          },
        ],
      },
      {
        kind: 'password',
        edits: [
          { type: 'name', value: 'Forum · café 🐙' },
          { type: 'account', value: 'alex@example.com' },
          {
            type: 'password',
            value: text('invented first value'),
          },
          {
            type: 'notes',
            value: text('invented\nnotes'),
          },
          { type: 'addWebsite', address: 'https://forum.example', subdomains: true },
          { type: 'iconHue', value: 120 },
          {
            type: 'sitePasskey',
            credentialId: new Uint8Array(16).fill(5),
            algorithm: 1,
            privateKey: new Uint8Array(32).fill(1),
            prfSecret: new Uint8Array(32).fill(9),
            countsByTime: false,
            rpId: 'forum.example',
            userHandle: new Uint8Array(8).fill(3),
            userName: 'alex@example.com',
            displayName: 'Alex',
            createdMs: 1_798_000_000_000n,
          },
        ],
      },
      {
        kind: 'token',
        edits: [
          { type: 'name', value: 'Deploy' },
          {
            type: 'token',
            value: text('invented-token'),
          },
          { type: 'tokenExpiry', value: 21_000n },
        ],
      },
      {
        kind: 'password',
        edits: [
          { type: 'name', value: 'Bank' },
          {
            type: 'password',
            value: text('invented locked value'),
          },
        ],
      },
      {
        kind: 'password',
        edits: [
          { type: 'name', value: 'Old shop' },
          {
            type: 'password',
            value: text('invented old value'),
          },
        ],
      },
    ])
    const idOf = (start: string) => vaults.entries(number).value.find(({ name }) => name.startsWith(start))!.id
    // An earlier version
    const form = {
      draft: crypto.randomUUID(),
      entry: idOf('Forum'),
      kind: 'password',
      changes: { secret: 'invented second value' },
      start: (await vaults.run(number, 'startForm', idOf('Forum'))).start,
    } as const
    await vaults.run(number, 'putDraft', form)
    const answer = await vaults.run(number, 'saveForm', form)
    if (answer?.type !== 'saved')
      throw new Error(answer?.type)
    await vaults.openEntry(number, idOf('Bank'), {
      password: text(password),
    })
    await vaults.run(number, 'lockEntry', idOf('Bank'))
    await vaults.closeEntry(number, idOf('Bank'))
    await vaults.run(number, 'trash', [
      idOf('Old shop'),
    ])
  }, number, PASSWORD)
}

async function make(browser: Browser): Promise<Released> {
  const page = await openApp(browser)
  const made: Made[] = []
  for (const kind of ['normal', 'strict'] as const) {
    const number = await create(page, `With a ${kind} kit`)
    await fill(page, number)
    const { code, backup } = await page.eval(async (number, password, kind) => {
      const { kit } = await vaults.run(number, 'newKit', {
        password: modules.toUtf8(password),
      }, kind)
      await vaults.run(number, 'confirmKit', kit.id)
      const exported = await vaults.run(number, 'startExport', kit.id)
      const backup = exported.file.toBase64()
      await vaults.run(number, 'finishExport', exported)
      return { code: kit.code, backup }
    }, number, PASSWORD, kind)
    made.push({
      kit: { kind, code },
      backup,
      entries: await entriesOf(page, number),
    })
  }
  const draft = { name: 'Unsaved form', secret: 'invented unsaved value' }
  await page.eval(changes => vaults.run(1, 'putDraft', {
    draft: 'open',
    entry: null,
    kind: 'password',
    changes,
    start: null,
  }), draft)
  const passkey = await page.eval(async (password) => {
    const secrets = {
      key: crypto.getRandomValues(new Uint8Array(32)),
      lock: crypto.getRandomValues(new Uint8Array(32)),
    }
    const kept = {
      key: secrets.key.toBase64(),
      lock: secrets.lock.toBase64(),
    }
    await vaults.run(1, 'addPasskey', {
      password: modules.toUtf8(password),
    }, { id: 'AAAA', salt: 'AAAA', lockSalt: 'AAAA' }, secrets)
    return kept
  }, PASSWORD)
  const server = await startServer()
  try {
    expect(await page.eval((address, invite, password) => vaults.connect(1, {
      type: 'server',
      address,
      invite,
    }, 'first', {
      password: modules.toUtf8(password),
    }), server.address, await server.invite(), PASSWORD)).toMatchObject({ type: 'synced', isUploaded: true })
    return {
      password: PASSWORD,
      storage: await takeStorage(page),
      vaults: made,
      draft,
      server: server.address,
      passkey,
    }
  }
  finally {
    await page.close()
    await server.stop()
  }
}

const version = process.env.Y3P_RELEASED
it.runIf(version)('makes the file of a release', async () => {
  const browser = await launch({
    extension: 'test',
    chrome: 'current',
    hosts: ['http://127.0.0.1/*'],
  })
  try {
    mkdirSync(FOLDER, { recursive: true })
    // Never one that is there already.
    writeFileSync(path.join(FOLDER, `${version}.json`), `${JSON.stringify(await make(browser), null, 2)}\n`, { flag: 'wx' })
  }
  finally {
    await browser.close()
  }
})

const files = existsSync(FOLDER)
  ? readdirSync(FOLDER).filter(name => name.endsWith('.json'))
  : []

describe.each(version
  ? []
  : files)('of %s', (file) => {
  const released: Released = JSON.parse(readFileSync(path.join(FOLDER, file), 'utf8'))
  let browsers: Browser[]
  beforeAll(async () => void (browsers = await Promise.all([1, 2, 3].map(() => launch({ extension: 'test', chrome: 'current' })))))
  afterAll(() => Promise.all(browsers?.map(browser => browser.close()) ?? []))

  it('opens the vaults that the browser has, with everything in them', async () => {
    const before = await browsers[0]!.page('test.html')
    await putStorage(before, released.storage)
    await before.close()
    const page = await openApp(browsers[0]!)
    for (const [at, { kit, entries }] of released.vaults.entries()) {
      expect(await unlock(page, at + 1, released.password)).toEqual({ type: 'open' })
      await hasLock(page, at + 1)
      expect(await entriesOf(page, at + 1, released.password)).toEqual(asNow(entries))
      expect(await page.eval(number => vaults.kit(number).value?.kind, at + 1)).toBe(kit.kind)
    }
    expect(await page.eval(async () => (await vaults.run(1, 'listDrafts')).map(({ name, opens }) => ({ name, opens })))).toEqual([
      { name: released.draft.name, opens: true },
    ])
    expect(await page.eval(async () => (await vaults.run(1, 'openDraft', 'open')).changes)).toEqual(released.draft)
    // Without the permission for the address, nothing is sent.
    expect(await page.eval(() => vaults.sync(1).value)).toMatchObject({ type: 'server', address: released.server })
    await lock(page, 1)
    expect(await page.eval(async key => await vaults.unlock(1, {
      passkey: Uint8Array.fromBase64(key),
    }, 30), released.passkey.key)).toEqual({ type: 'open' })
    expect(await page.eval(async (lock) => {
      const { id } = vaults.entries(1).value.find(({ name }) => name === 'Bank')!
      await vaults.openEntry(1, id, {
        passkey: Uint8Array.fromBase64(lock),
      })
      const found = await vaults.run(1, 'secret', id, 'password')
      await vaults.closeEntry(1, id)
      return found
    }, released.passkey.lock)).toEqual({ text: 'invented locked value' })
  })

  it('opens the second copies when the database has lost the vaults', async () => {
    const before = await browsers[2]!.page('test.html')
    await putStorage(before, released.storage, false)
    await before.close()
    const page = await openApp(browsers[2]!)
    expect(await problems(page)).toHaveLength(released.vaults.length)
    for (const [at, { entries }] of released.vaults.entries()) {
      expect(await page.eval(async (number, password) => {
        const { state, choice } = await vaults.storeProblem(number)
        const { type } = await vaults.takeSecondCopy(choice, {
          password: modules.toUtf8(password),
        })
        return { state, type }
      }, at + 1, released.password)).toEqual({ state: 'missing', type: 'open' })
      await hasLock(page, at + 1)
      expect(await entriesOf(page, at + 1, released.password)).toEqual(asNow(entries))
    }
  })

  it('restores the backups with their kits', async () => {
    const page = await openApp(browsers[1]!)
    for (const { kit, backup, entries } of released.vaults) {
      const number = await page.eval(async (file, { kind, code }, password) => {
        const preview = await vaults.openBackup(new Blob([
          Uint8Array.fromBase64(file),
        ]), {
          kit: modules.toUtf8(code),
          ...kind === 'strict' && {
            password: modules.toUtf8(password),
          },
        })
        if (preview.type !== 'restore')
          throw new Error(preview.type)
        const made = await preview.restore('Phone', modules.toUtf8(password))
        return made.number
      }, backup, kit, released.password)
      await hasLock(page, number)
      expect(await entriesOf(page, number, released.password)).toEqual(asNow(entries))
    }
  })
})

it.skipIf(version)('has a file of a release', () => {
  expect(files).not.toEqual([])
})
