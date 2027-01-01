import type { Browser, Page } from '@local/browser-tests'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { create, openApp, PASSWORD, unlock } from './vault-help'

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
  draft: string
}

/** Everything in the database and in `chrome.storage.local`, as it is. Nothing of y3p reads it. */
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
    return {
      version,
      stores,
      local: plain(await chrome.storage.local.get(null)),
    }
  })
}

/** Before any page of y3p is open there. */
function putStorage(page: Page, storage: unknown): Promise<void> {
  return page.eval(async (given) => {
    const { version, stores, local } = given as { version: number, stores: Record<string, [IDBValidKey, unknown][]>, local: unknown }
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
          rows.forEach(([key, value]) => store.put(real(value), key))
        }
      }
      request.onsuccess = () => {
        request.result.close()
        resolve()
      }
    })
    await chrome.storage.local.set(real(local) as object)
  }, storage)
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
  const draft = 'Unsaved form'
  await page.eval((name, secret) => vaults.run(1, 'putDraft', {
    draft: 'open',
    entry: null,
    kind: 'password',
    changes: { name, secret },
    start: null,
  }), draft, 'invented unsaved value')
  return {
    password: PASSWORD,
    storage: await takeStorage(page),
    vaults: made,
    draft,
  }
}

const version = process.env.Y3P_RELEASED
it.runIf(version)('makes the file of a release', async () => {
  const browser = await launch({ extension: 'test', chrome: 'current' })
  try {
    // Never one that is there already.
    writeFileSync(path.join(FOLDER, `${version}.json`), `${JSON.stringify(await make(browser), null, 2)}\n`, { flag: 'wx' })
  }
  finally {
    await browser.close()
  }
})

const files = readdirSync(FOLDER).filter(name => name.endsWith('.json'))

describe.each(version
  ? []
  : files)('of %s', (file) => {
  const released: Released = JSON.parse(readFileSync(path.join(FOLDER, file), 'utf8'))
  let browsers: Browser[]
  beforeAll(async () => void (browsers = await Promise.all([1, 2].map(() => launch({ extension: 'test', chrome: 'current' })))))
  afterAll(() => Promise.all(browsers?.map(browser => browser.close()) ?? []))

  it('opens the vaults that the browser has, with everything in them', async () => {
    const before = await browsers[0]!.page('test.html')
    await putStorage(before, released.storage)
    await before.close()
    const page = await openApp(browsers[0]!)
    for (const [at, { kit, entries }] of released.vaults.entries()) {
      expect(await unlock(page, at + 1, released.password)).toEqual({ type: 'open' })
      expect(await entriesOf(page, at + 1, released.password)).toEqual(entries)
      expect(await page.eval(number => vaults.kit(number).value?.kind, at + 1)).toBe(kit.kind)
    }
    expect(await page.eval(async () => (await vaults.run(1, 'listDrafts')).map(({ name, opens }) => ({ name, opens })))).toEqual([
      { name: released.draft, opens: true },
    ])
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
      expect(await entriesOf(page, number, released.password)).toEqual(entries)
    }
  })
})

it.skipIf(version)('has a file of a release', () => {
  expect(files).not.toEqual([])
})
