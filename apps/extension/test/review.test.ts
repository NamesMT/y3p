import type { Review } from '@local/app/import/review'
import type { Browser, Page } from '@local/browser-tests'
import type { ImportRow } from '@local/ui'
import type { CodeItem, Found } from '@y3p/import'
import { readFileSync } from 'node:fs'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, expect, it, vi } from 'vitest'
import { PARTS } from './codes'
import { closePages, codeOf, create, names, openApp, reached, stopAt, unlock } from './vault-help'

// From what the import worker read into a vault, in the test build. Everything in it is invented.

declare const found: Found
declare const list: Review

let browser: Browser
beforeAll(async () => {
  browser = await launch({ extension: 'test', chrome: 'current' })
})
afterEach(closePages)
afterAll(() => browser?.close())

interface Entry {
  name: string
  /** The byte of which its secret is made. */
  secret: number
  account?: string
  notes?: string
  websites?: string[]
}

/** Gives a page these entries as if they had been read. */
async function read(page: Page, number: number, entries: Entry[], refused: { position: number, name: string | null, reason: 'counter' | 'secret' }[] = []): Promise<void> {
  await page.eval(({ number, entries, refused }) => {
    const { toUtf8 } = modules
    const found: Found = {
      entries: entries.map(({ name, secret, account, notes, websites = [] }) => ({
        name: toUtf8(name) as Uint8Array<ArrayBuffer>,
        account: account === undefined
          ? null
          : toUtf8(account) as Uint8Array<ArrayBuffer>,
        notes: notes === undefined
          ? null
          : toUtf8(notes) as Uint8Array<ArrayBuffer>,
        websites: websites.map(website => toUtf8(website) as Uint8Array<ArrayBuffer>),
        secret: new Uint8Array(20).fill(secret),
        algorithm: 'sha1',
        digits: 6,
        period: 30,
      })),
      refused: refused.map(({ name, ...one }) => ({
        ...one,
        name: name === null
          ? null
          : toUtf8(name) as Uint8Array<ArrayBuffer>,
      })),
      part: null,
    }
    Object.assign(globalThis, {
      found,
      list: modules.review(vaults, number, found),
    })
  }, { number, entries, refused })
}

const look = (page: Page) => page.eval(() => list.look())
const add = (page: Page, chosen: number[]) => page.eval(chosen => list.add(chosen), chosen)
function isWiped(page: Page) {
  return page.eval(() => (found.entries as CodeItem[]).every(({ secret, notes }) =>
    [
      secret,
      ...(notes
        ? [notes]
        : []),
    ].every(bytes => bytes.length > 0 && bytes.every(byte => byte === 0))))
}
/** What the user would import without a click on a row. */
const chosenIn = (rows: ImportRow[]) => rows.filter(({ chosen }) => chosen).map(({ index }) => index)

it('lists every kind of entry, and saves only the chosen ones', async () => {
  const page = await openApp(browser)
  const number = await create(page, 'Home')
  await read(page, number, [
    { name: 'Forum', secret: 1 },
    { name: 'Old forum', secret: 2 },
    { name: 'Bank', secret: 3 },
  ])
  await add(page, [0, 1, 2])
  await page.eval((number) => {
    const { id } = vaults.entries(number).value.find(({ name }) => name === 'Old forum')!
    return vaults.run(number, 'trash', [id])
  }, number)

  await read(page, number, [
    {
      name: 'GitHub',
      secret: 4,
      account: 'alex',
      websites: ['GitHub.com', 'two words'],
    },
    { name: 'Forum', secret: 1, notes: 'Second phone' },
    { name: 'New forum', secret: 2 },
    { name: 'Bank', secret: 5 },
    { name: 'Copy', secret: 4, account: 'minh' },
    { name: '', secret: 6 },
  ], [
    { position: 2, name: 'Metro Pass', reason: 'counter' },
    { position: 8, name: null, reason: 'secret' },
  ])
  const row = {
    account: null,
    withEntry: null,
    chosen: false,
    reason: null,
    websites: [],
    differs: [],
    leftOut: [],
  }
  const rows = await look(page)
  expect(rows).toEqual([
    {
      ...row,
      index: 0,
      name: 'GitHub',
      account: 'alex',
      already: 'no',
      inTrash: false,
      chosen: true,
      websites: ['https://github.com'],
      leftOut: ['two words'],
    },
    {
      ...row,
      index: 1,
      name: 'Metro Pass',
      already: 'invalid',
      reason: 'counter',
    },
    {
      ...row,
      index: 2,
      name: 'Forum',
      already: 'same',
      withEntry: 'Forum',
      inTrash: false,
      differs: ['notes'],
    },
    {
      ...row,
      index: 3,
      name: 'New forum',
      already: 'same',
      withEntry: 'Old forum',
      inTrash: true,
    },
    {
      ...row,
      index: 4,
      name: 'Bank',
      already: 'sameName',
      withEntry: 'Bank',
      inTrash: false,
      chosen: true,
    },
    {
      ...row,
      index: 5,
      name: 'Copy',
      account: 'minh',
      already: 'repeated',
      withEntry: 'GitHub',
      inTrash: false,
      differs: ['account'],
    },
    {
      ...row,
      index: 6,
      name: '',
      already: 'no',
      inTrash: false,
      chosen: true,
    },
    {
      ...row,
      index: 7,
      name: '',
      already: 'invalid',
      reason: 'secret',
    },
  ])

  await page.eval(() => list.restore(3))
  expect((await look(page))[3]).toMatchObject({ already: 'same', inTrash: false })
  expect(await isWiped(page)).toBe(false)
  await add(page, chosenIn(rows))
  expect(await names(page, number)).toEqual([
    '',
    'Bank',
    'Bank',
    'Forum',
    'GitHub',
    'Old forum',
  ])
  expect(await isWiped(page)).toBe(true)

  // An entry without a name stays grey, as in the form.
  const entries = await page.eval(number => vaults.entries(number).value, number)
  expect(entries.find(({ name }) => name === 'GitHub')).toMatchObject({
    account: 'alex',
    hue: expect.any(Number),
    websites: [
      { address: 'https://github.com', subdomains: false },
    ],
  })
  expect(entries.find(({ name }) => name === '')!.hue).toBeNull()
})

it('takes a file of another app and the parts of an export, and knows them the second time', async () => {
  const page = await openApp(browser)
  const number = await create(page, 'Home')
  const file = new Uint8Array(readFileSync(new URL('../../../crates/y3p-import/tests/files/authenticator-8.0.2.json', import.meta.url)))
  const readAgain = () => page.eval(async ({ number, file, texts }) => {
    const reading = await modules.readOnce({
      type: 'file',
      file: new Blob([
        Uint8Array.fromBase64(file),
      ]),
      password: null,
    }, modules.FILE_LIMIT)
    let parts: Parameters<typeof modules.joinParts>[0] = []
    for (const text of texts) {
      const part = await modules.readOnce({
        type: 'text',
        text: new TextEncoder().encode(text),
      }, modules.PICTURE_LIMIT)
      if ('found' in part)
        parts = modules.joinParts(parts, part.found) as typeof parts
    }
    if (!('found' in reading))
      throw new Error(reading.problem)
    const all = [
      reading.found,
      modules.foundIn(parts),
    ]
    return await Promise.all(all.map(async (found) => {
      const list = modules.review(vaults, number, found)
      const rows = await list.look()
      const chosen = rows.filter(({ chosen }) => chosen).map(({ index }) => index)
      await list.add(chosen)
      return rows.map(({ index, already }) => `${index} ${already}`)
    }))
  }, {
    number,
    file: file.toBase64(),
    texts: PARTS.map(({ text }) => text),
  })

  const [first, parts] = await readAgain()
  expect(first!.filter(row => row.endsWith(' no')).length).toBeGreaterThan(2)
  expect(parts).toEqual([
    '0 no',
    '1 no',
    '2 invalid',
    '3 no',
    '4 no',
  ])
  const count = (await names(page, number)).length
  const [again, partsAgain] = await readAgain()
  expect(again!.some(row => row.endsWith(' no'))).toBe(false)
  expect(partsAgain).toEqual([
    '0 same',
    '1 same',
    '2 invalid',
    '3 same',
    '4 same',
  ])
  expect(await names(page, number)).toHaveLength(count)
})

it('keeps the state from before a large import as an earlier copy', async () => {
  const page = await openApp(browser)
  const number = await create(page, 'Home')
  await page.eval(() => void modules.startTestWorker())
  const worker = await page.worker('tests')
  await vi.waitFor(async () => expect(await worker.eval(() => 'workerModules' in globalThis)).toBe(true), 10_000)
  await worker.eval(() => workerModules.store.open())
  const before = () => worker.eval(number => workerModules.store.befores(number), number)
  const entries = Array.from({ length: 19 }, (_, at) => ({ name: `Entry ${at}`, secret: at }))
  await read(page, number, entries.slice(0, 9))
  await add(page, entries.slice(0, 9).map((_, at) => at))
  expect(await before()).toEqual([null])
  await read(page, number, entries.slice(9))
  await add(page, entries.slice(9).map((_, at) => at))
  expect(await before()).toEqual([null, 'import'])
  expect(await names(page, number)).toHaveLength(19)
})

it('wipes the secrets when the vault locks, or the user gives up, and adds nothing then', async () => {
  const page = await openApp(browser)
  const [home, work] = [await create(page, 'Home'), await create(page, 'Work')]
  const entries = [
    { name: 'GitHub', secret: 1, notes: 'Second phone' },
  ]
  await read(page, home, entries)
  await look(page)
  await page.eval(number => void vaults.lock(number), work)
  expect(await isWiped(page)).toBe(false)
  // In the same handler, because a frozen page may have no other
  expect(await page.eval((number) => {
    void vaults.lock(number)
    return (found.entries[0] as CodeItem).secret.every(byte => byte === 0)
  }, home)).toBe(true)
  expect(await isWiped(page)).toBe(true)
  expect(await codeOf(add(page, [0]))).toBe('NoDraft')

  const third = await create(page, 'Third')
  await read(page, third, entries)
  await page.eval(() => list.giveUp())
  expect(await isWiped(page)).toBe(true)
  expect(await codeOf(look(page))).toBe('NoDraft')
  // For a vault that is locked already
  await read(page, home, entries)
  expect(await isWiped(page)).toBe(true)
  expect(await names(page, third)).toEqual([])
})

it('adds nothing more if the vault locks while it adds', async () => {
  const page = await openApp(browser, { stops: true })
  const number = await create(page, 'Home')
  await read(page, number, [
    { name: 'GitHub', secret: 1 },
  ])
  const worker = await stopAt(page, 'before the transaction')
  const adding = codeOf(add(page, [0]))
  await reached(worker, 'before the transaction')
  await page.eval(number => void vaults.lock(number), number)
  expect(await adding).toBe('NotKnown')
  expect(await isWiped(page)).toBe(true)
  await unlock(page, number)
  // Its secrets are only zeros now.
  expect(await codeOf(add(page, [0]))).toBe('NoDraft')
  expect(await names(page, number)).toEqual([])
})

it('saves them once after two clicks', async () => {
  const page = await openApp(browser)
  const number = await create(page, 'Home')
  await read(page, number, [
    { name: 'GitHub', secret: 1 },
  ])
  expect(await page.eval(async () => {
    const results = await Promise.allSettled([
      list.add([0]),
      list.add([0]),
    ])
    return results.map(({ status }) => status)
  })).toEqual(['fulfilled', 'rejected'])
  expect(await names(page, number)).toEqual(['GitHub'])
})

it.each([
  ['before the transaction', 'no'],
  ['after the transaction', 'same'],
])('shows what was saved if another vault locks %s', async (step, already) => {
  const page = await openApp(browser, { stops: true })
  const [home, work] = [await create(page, 'Home'), await create(page, 'Work')]
  await read(page, home, [
    { name: 'GitHub', secret: 1 },
  ])
  const worker = await stopAt(page, step)
  const adding = codeOf(add(page, [0]))
  await reached(worker, step)
  await page.eval(number => void vaults.lock(number), work)
  expect(await adding).toBe('NotKnown')
  const rows = await look(page)
  expect(rows).toMatchObject([
    { already },
  ])
  expect(await isWiped(page)).toBe(false)
  await add(page, chosenIn(rows))
  expect(await names(page, home)).toEqual(['GitHub'])
})
