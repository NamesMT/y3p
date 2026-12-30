import type { Browser, Context, Page } from '@local/browser-tests'
import type { Saved } from './page/store'
import { hash } from 'node:crypto'
import { globSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { hasSmallDisks, launch, tested } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { add, begin, everything, KINDS, look, openPage, profileFolder, saved, start } from './store-help'

// The store in the test build: ordinary saves, crashes at every step, and a full disk.

/** What the files of the database and of the second copies have in them. */
function savesIn(profile: string): Record<string, string> {
  const files = globSync(['Default/IndexedDB/**', 'Default/File System/**/[0-9]*[0-9]'], { cwd: profile, withFileTypes: true })
    .filter(file => file.isFile())
    .map(file => path.join(file.parentPath, file.name))
  expect(files.filter(file => /\/\d{8}$/.test(file))).toHaveLength(3)
  return Object.fromEntries(files.map(file => [
    file,
    hash('sha256', readFileSync(file)),
  ]))
}

/** Runs until it stands still at a step, and gives nothing: see `stop` in `page/store.ts`. */
async function runUntil(worker: Context, step: string, run: () => unknown): Promise<void> {
  await worker.eval(step => workerModules.store.stop(step), step)
  await worker.eval(run)
  await expect.poll(() => worker.eval(() => workerModules.store.steps().at(-1)), { timeout: 10_000 }).toBe(step)
}

describe.each(['SQLite', 'LevelDB'] as const)('with %s', (kind) => {
  describe('one page', () => {
    let browser: Browser
    let worker: Context
    beforeAll(async () => {
      browser = await launch({
        extension: 'test',
        chrome: 'current',
        args: KINDS[kind],
      })
    })
    afterAll(() => browser?.close())

    /** Each test has a vault of its own, and its number. */
    async function newVault(): Promise<number> {
      ({ worker } = await openPage(browser))
      return await worker.eval(() => workerModules.store.create('first')) as number
    }

    it('saves a vault and gives it back', async () => {
      const number = await newVault()
      expect(await add(worker, 'second', { number })).toEqual(saved(2))
      const state = {
        count: 2,
        names: ['first', 'second'],
        passwordSet: 1,
      }
      expect(await look(worker, number)).toEqual({ verdict: 'fine', row: state, copy: state })
      const { files, copies } = await everything(worker, number)
      expect(files).toEqual([
        {
          ...state,
          count: 1,
          names: ['first'],
        },
        state,
      ])
      expect(copies).toEqual([
        {
          names: ['first'],
          before: null,
        },
      ])
    })

    it('waits for the disk with every change, not only for the system', async () => {
      const number = await newVault()
      await worker.eval(() => {
        const { prototype } = IDBDatabase
        const { transaction } = prototype
        Object.assign(globalThis, { changes: [] })
        prototype.transaction = function (...args) {
          const started = transaction.apply(this, args)
          if (started.mode !== 'readonly')
            (globalThis as any).changes.push(started.durability)
          return started
        }
      })
      await add(worker, 'second', { number })
      await worker.eval(number => workerModules.store.putDraft('form', number), number)
      await worker.eval(number => workerModules.store.erase(number), number)
      expect(await worker.eval(() => (globalThis as any).changes)).toEqual(['strict', 'strict', 'strict'])
    })

    it('never uses a number again', async () => {
      const number = await newVault()
      await worker.eval(number => workerModules.store.add('removed', { number, removedAt: 5 }), number)
      expect(await worker.eval(number => workerModules.store.erase(number), number)).toBe('erased')
      expect(await worker.eval(() => workerModules.store.numbers())).not.toContain(number)
      expect(await worker.eval(last => workerModules.store.create('next', last), number)).toBe(number + 1)
    })

    it('gives two pages that make a vault at once different numbers', async () => {
      const pages = [await openPage(browser), await openPage(browser), await openPage(browser)]
      const numbers = await Promise.all(pages.map(({ worker }) =>
        worker.eval(() => workerModules.store.create('at once'))))
      expect(new Set(numbers).size).toBe(3)
    })

    it('makes nothing of a vault that is not there', async () => {
      await newVault()
      expect(await worker.eval(() => workerModules.store.start(99))).toBe('NoVault')
      expect(await add(worker, 'none', { number: 99 })).toBe('NoVault')
      expect(await worker.eval(() => workerModules.store.putDraft('d', 99))).toBe('NoVault')
      expect(await look(worker, 99)).toEqual({ verdict: 'fine', row: null, copy: null })
      expect(await worker.eval(() => workerModules.store.numbers())).not.toContain(99)
    })

    it('has no earlier copy for a save that leaves the file as it was', async () => {
      const number = await newVault()
      const before = await everything(worker, number)
      await worker.eval(number => workerModules.store.confirmKit('kit', number), number)
      expect((await everything(worker, number)).copies).toEqual(before.copies)
      expect((await look(worker, number)).row!.count).toBe(2)
    })

    it('dates an earlier copy by when its file was saved, not by a later save of something else', async () => {
      const number = await newVault()
      const dates = () => worker.eval(number => workerModules.store.dates(number), number)
      const { row: first } = await dates()
      await worker.eval(() => {
        const { now } = Date
        Date.now = () => now() + 3_600_000
      })
      await worker.eval(number => workerModules.store.confirmKit('kit', number), number)
      expect(await dates()).toEqual({ row: first, copies: [] })
      await add(worker, 'second', { number })
      const { row, copies } = await dates()
      expect(copies).toEqual([first])
      expect(row).toBeGreaterThanOrEqual(first + 3_600_000)
    })

    it('keeps nothing of the replaced file, writes earlier copies again, and deletes them', async () => {
      const number = await newVault()
      await add(worker, 'second', { number })
      await add(worker, 'third', { number, copies: 'again', before: 'import' })
      expect((await everything(worker, number)).copies).toEqual([
        {
          names: ['again'],
          before: null,
        },
        {
          names: ['first', 'second'],
          before: 'import',
        },
      ])
      await add(worker, 'fourth', { number, copies: null, replaced: null })
      expect((await everything(worker, number)).copies).toEqual([])
    })

    it('saves and deletes drafts alone, and with the vault', async () => {
      const number = await newVault()
      const before = await everything(worker, number)
      const put = (id: string) => worker.eval((id, number) => workerModules.store.putDraft(id, number), id, number)
      expect(await put('a')).toBe('put')
      expect(await put('b')).toBe('put')
      // It can have what was erased since.
      expect(await worker.eval(number => workerModules.store.putDraft('b', number, 'another erasure'), number)).toBe('Changed')
      await worker.eval(number => workerModules.store.dropDraft('a', number), number)
      expect(await everything(worker, number)).toEqual({
        ...before,
        drafts: ['b'],
      })
      await add(worker, 'from the form', {
        number,
        dropDrafts: ['b'],
        putDrafts: ['c'],
      })
      expect((await everything(worker, number)).drafts).toEqual(['c'])

      // Not for a removed vault: nobody would find it there.
      await add(worker, 'removed', { number, removedAt: 5 })
      expect(await put('d')).toBe('NoVault')
    })

    it('finds nothing wrong if five marks were not written, and goes on', async () => {
      const number = await newVault()
      for (let i = 0; i < 5; i++)
        await add(worker, `without ${i}`, { number, withoutMark: true })
      expect((await look(worker, number)).verdict).toBe('fine')
      expect(await add(worker, 'last', { number })).toEqual(saved(7))
    })

    it('does not add an entry twice when the first try failed', async () => {
      const number = await newVault()
      await worker.eval(() => {
        const { put } = IDBObjectStore.prototype
        IDBObjectStore.prototype.put = function () {
          IDBObjectStore.prototype.put = put
          throw new DOMException('No space', 'QuotaExceededError')
        }
      })
      expect(await add(worker, 'bank', { number })).toBe('NotSaved')
      expect(await add(worker, 'bank', { number })).toEqual(saved(2))
      expect((await look(worker, number)).row!.names).toEqual(['first', 'bank'])
    })

    it('says that the vault is saved but its second copy is not, and writes it at the next start', async () => {
      const number = await newVault()
      const { page, worker: broken } = await openPage(browser)
      await broken.eval(() => {
        FileSystemFileHandle.prototype.createSyncAccessHandle = async () => {
          throw new DOMException('No space', 'QuotaExceededError')
        }
      })
      expect(await add(broken, 'shop', { number })).toEqual(saved(2, { secondCopy: 'failed' }))
      expect(await look(broken, number)).toMatchObject({
        verdict: 'copyBehind',
        row: { count: 2 },
        copy: { count: 1 },
      })
      await page.close()
      expect(await worker.eval(number => workerModules.store.start(number), number)).toEqual(saved(2))
      expect((await look(worker, number)).verdict).toBe('fine')
    })

    it('makes and saves vaults without the private file storage, and says that they have no second copy', async () => {
      const { page, worker: broken } = await openPage(browser)
      await broken.eval(() => {
        StorageManager.prototype.getDirectory = async () => {
          throw new DOMException('Broken', 'UnknownError')
        }
      })
      const number = await broken.eval(() => workerModules.store.create('first', 1000)) as number
      expect(number).toBeGreaterThan(1000)
      expect(await add(broken, 'second', { number })).toEqual(saved(2, { secondCopy: 'failed' }))
      expect(await look(broken, number)).toMatchObject({
        verdict: 'copyBehind',
        row: { count: 2 },
        copy: null,
      })
      await page.close()
    })

    it('knows that a file still has the old password, until it is written again', async () => {
      const number = await newVault()
      await add(worker, 'second', { number })
      const { page, worker: broken } = await openPage(browser)
      // Only the first of the two files can be written.
      await broken.eval(() => {
        const { createSyncAccessHandle } = FileSystemFileHandle.prototype
        FileSystemFileHandle.prototype.createSyncAccessHandle = function () {
          FileSystemFileHandle.prototype.createSyncAccessHandle = async () => {
            throw new DOMException('No space', 'QuotaExceededError')
          }
          return createSyncAccessHandle.call(this)
        }
      })
      expect(await add(broken, 'third', { number, password: true })).toEqual(saved(3, { oldCopyLeft: true }))
      expect(await add(broken, 'fourth', { number })).toMatchObject({ oldCopyLeft: true })
      await page.close()
      expect(await worker.eval(number => workerModules.store.start(number), number)).toEqual(saved(4))
      const { files } = await everything(worker, number)
      expect(files.map(file => file?.passwordSet)).toEqual([2, 2])
    })

    it('closes for a page that deletes the database, and says so', async () => {
      await newVault()
      await worker.eval(() => new Promise((resolve) => {
        const request = indexedDB.open('y3p', 2)
        request.onupgradeneeded = () => request.transaction!.abort()
        request.onerror = resolve
      }))
      expect(await add(worker, 'closed')).toBe('Closed')
      expect(await worker.eval(() => workerModules.store.open())).toBe('open')
      expect(await add(worker, 'open again')).toMatchObject({ secondCopy: 'written' })
    })
  })

  it('has every save of three pages, while a fourth opens the vault and never sees a problem', async () => {
    const browser = await start(kind)
    const pages = [await openPage(browser), await openPage(browser), await openPage(browser)]
    const { worker: reader } = await openPage(browser)
    await reader.eval(() => workerModules.store.create('first'))
    // So slow that others save while it reads
    await reader.eval(() => {
      const { getFile } = FileSystemFileHandle.prototype
      FileSystemFileHandle.prototype.getFile = async function () {
        await new Promise(resolve => setTimeout(resolve, 50))
        return await getFile.call(this)
      }
    })

    const state = { isSaving: true }
    const saving = Promise.all(pages.map(async ({ worker }, page) => {
      const counts: number[] = []
      for (let i = 0; i < 20; i++)
        counts.push((await add(worker, `${page}-${i}`) as Saved).count)
      return counts
    })).finally(() => state.isSaving = false)
    const seen: unknown[] = []
    while (state.isSaving) {
      const { verdict } = await look(reader)
      // A verdict without the lock counts only if it is the same again under it.
      seen.push(verdict)
      if (verdict !== 'fine' && verdict !== 'copyBehind')
        seen.push(await begin(reader))
    }
    const counts = (await saving).flat()
    expect(counts.toSorted((a, b) => a - b)).toEqual(Array.from({ length: 60 }, (_, i) => i + 2))
    expect(new Set(seen.filter(seen => seen !== 'fine' && seen !== 'copyBehind'))).toEqual(new Set())
    expect(seen.length).toBeGreaterThan(3)

    const { row, copy } = await look(reader)
    expect(new Set(row!.names).size).toBe(61)
    expect(copy).toEqual(row)
  })

  describe('after a crash', () => {
    /** A profile with a vault of four saves and a draft. */
    async function prepare(browser: Browser): Promise<{ page: Page, worker: Context }> {
      const opened = await openPage(browser)
      const { worker } = opened
      await worker.eval(() => workerModules.store.create('first'))
      for (const name of ['second', 'third'])
        await add(worker, name)
      await worker.eval(() => workerModules.store.putDraft('form'))
      return opened
    }

    const runs = {
      'a save': () => void workerModules.store.add('fourth', {
        dropDrafts: ['form'],
      }),
      'a new password': () => void workerModules.store.add('fourth', {
        password: true,
        dropDrafts: ['form'],
        copies: 'again',
        replaced: null,
      }),
    }

    it.each(['a save', 'a new password'] as const)('has the state before or after %s, whatever the step', async (what) => {
      const run = runs[what]
      const first = await start(kind)
      const { worker } = await prepare(first)
      await worker.eval(() => workerModules.store.stop())
      await worker.eval(run)
      await expect.poll(async () => (await look(worker)).copy?.count, { timeout: 10_000 }).toBe(4)
      const steps = await worker.eval(() => workerModules.store.steps())
      expect(steps).toContain('in the transaction')
      expect(steps.filter(step => step.startsWith('half of'))).toHaveLength(what === 'a save'
        ? 1
        : 2)

      for (const step of steps) {
        const profile = profileFolder()
        const browser = await start(kind, { profile })
        const { worker } = await prepare(browser)
        await runUntil(worker, step, run)
        await browser.kill()

        const again = await start(kind, { profile })
        const { worker: after } = await openPage(again)
        const { verdict } = await look(after)
        expect(['fine', 'copyBehind'], step).toContain(verdict)
        const result = await begin(after)
        expect(result, step).toMatchObject({ secondCopy: 'written', oldCopyLeft: false })
        const { row, files, copies, drafts } = await everything(after)
        const isSaved = row!.names.includes('fourth')
        if (step !== 'in the transaction')
          expect(isSaved, step).toBe(steps.indexOf(step) >= steps.indexOf('after the transaction'))
        expect(row!.names).toEqual([
          'first',
          'second',
          'third',
          ...(isSaved
            ? ['fourth']
            : []),
        ])
        // The draft goes with the save, or stays with the old state.
        expect(drafts, step).toEqual(isSaved
          ? []
          : ['form'])
        expect(files, step).toContainEqual(row)
        if (what === 'a new password') {
          const old = [row, ...files].filter(state => state?.passwordSet === 1)
          expect(old, step).toHaveLength(isSaved ? 0 : 3)
          expect(copies.every(({ names }) => names?.[0] === 'again'), step).toBe(isSaved)
        }
        expect(await add(after, 'after it'), step).toMatchObject({ count: row!.count + 1 })
        await again.close()
      }
    }, 240_000)

    it('never offers a vault again that was erased, whatever the step', async () => {
      const first = await start(kind)
      const { worker } = await prepare(first)
      await add(worker, 'removed', { removedAt: 5 })
      await worker.eval(() => workerModules.store.stop())
      await worker.eval(() => workerModules.store.erase())
      const steps = await worker.eval(() => workerModules.store.steps())
      expect(steps).toEqual([
        'under the lock',
        'a file erased',
        'a file erased, 2',
        'before the transaction',
        'in the transaction',
        'after the transaction',
      ])

      for (const step of steps) {
        const profile = profileFolder()
        const browser = await start(kind, { profile })
        const { worker } = await prepare(browser)
        await add(worker, 'removed', { removedAt: 5 })
        await worker.eval(() => workerModules.store.forgetMark())
        await runUntil(worker, step, () => void workerModules.store.erase())
        await browser.kill()

        const again = await start(kind, { profile })
        const { worker: after } = await openPage(again)
        // Either still a removed vault, which can be erased again, or nothing.
        const { verdict, row } = await look(after)
        expect(['fine', 'copyBehind'], step).toContain(verdict)
        const isThere = steps.indexOf(step) < steps.indexOf('in the transaction')
        if (step !== 'in the transaction')
          expect(Boolean(row), step).toBe(isThere)
        expect(await begin(after), step).toEqual(row
          ? expect.objectContaining({ count: 4 })
          : 'NoVault')
        await after.eval(() => workerModules.store.erase())
        expect(await everything(after), step).toEqual({
          row: null,
          files: [null, null],
          copies: [],
          drafts: [],
        })
        expect(await after.eval(() => workerModules.store.numbers()), step).toEqual([])
        await again.close()
      }
    }, 240_000)

    it('leaves nothing of an erased vault if a second page puts it back or saves a draft at any step', async () => {
      const browser = await start(kind)
      const { worker: other } = await openPage(browser)
      for (const step of [
        'under the lock',
        'a file erased',
        'a file erased, 2',
        'before the transaction',
        'in the transaction',
        'after the transaction',
      ]) {
        const { page, worker } = await prepare(browser)
        await add(worker, 'removed', { removedAt: 5 })
        await worker.eval(() => workerModules.store.forgetMark())
        // It goes on after a moment, and the others are already waiting for the lock then.
        await runUntil(worker, step, () => void workerModules.store.erase())
        const puttingBack = add(other, 'put back', { removedAt: null })
        const draft = await other.eval(() => workerModules.store.putDraft('late'))
        await worker.eval(() => workerModules.store.goOn())
        expect(draft, step).toBe('NoVault')
        expect(await puttingBack, step).toBe('NoVault')
        expect(await look(other), step).toEqual({ verdict: 'fine', row: null, copy: null })
        expect(await everything(other), step).toEqual({
          row: null,
          files: [null, null],
          copies: [],
          drafts: [],
        })
        await page.close()
      }
    })

    it('has every confirmed save after the whole browser was killed while three pages save', async () => {
      const profile = profileFolder()
      const confirmed: string[] = []
      for (let round = 0; round < 4; round++) {
        const browser = await start(kind, { profile })
        const pages = [await openPage(browser), await openPage(browser), await openPage(browser)]
        if (!round)
          await pages[0]!.worker.eval(() => workerModules.store.create('first'))
        const { verdict, row } = await look(pages[0]!.worker)
        expect(['fine', 'copyBehind']).toContain(verdict)
        expect(confirmed.filter(name => !row!.names.includes(name))).toEqual([])

        const before = confirmed.length
        const saving = pages.map(async ({ worker }, page) => {
          for (let i = 0; ; i++) {
            const name = `${round}-${page}-${i}`
            expect(await add(worker, name)).toMatchObject({ secondCopy: 'written' })
            confirmed.push(name)
          }
        })
        // In the middle of any step
        await vi.waitFor(() => expect(confirmed.length).toBeGreaterThan(before + 5), 10_000)
        await new Promise(resolve => setTimeout(resolve, 15 * round))
        await browser.kill()
        for (const { status, reason } of await Promise.allSettled(saving) as PromiseRejectedResult[]) {
          expect([
            status,
            String(reason),
          ]).toEqual([
            'rejected',
            expect.stringMatching(/gone/),
          ])
        }
      }
    })
  })

  it('does not wait for ever for a frozen page that holds the lock, and saves other vaults', async () => {
    const browser = await start(kind)
    const { page, worker } = await openPage(browser)
    const { worker: other } = await openPage(browser)
    await other.eval(() => workerModules.store.create('first'))
    await other.eval(() => workerModules.store.create('another vault'))
    await runUntil(worker, 'before the transaction', () => void workerModules.store.add('frozen'))
    await browser.freeze(page)

    const from = Date.now()
    expect(await add(other, 'waits')).toBe('Busy')
    expect(Date.now() - from).toBeGreaterThan(4500)
    expect(Date.now() - from).toBeLessThan(12_000)
    expect(await add(other, 'free', { number: 2 })).toEqual(saved(2))
    expect(await other.eval(() => workerModules.store.putDraft('form'))).toBe('put')
    expect((await look(other)).verdict).toBe('fine')

    await page.close()
    expect(await add(other, 'waits')).toEqual(saved(2))
  })

  // Chrome 157 can empty a database of the older kind when it is used on a full disk.
  describe.runIf(hasSmallDisks())('on a full disk', () => {
    it('keeps what it has, however often the user tries, and goes on when there is space', async () => {
      const browser = await start(kind, { disk: 100 })
      const { worker } = await openPage(browser)
      await worker.eval(() => workerModules.store.create('first'))
      await add(worker, 'second')
      const before = await everything(worker)
      for (const free of [900, 300, 100, 30, 0, 0, 0]) {
        browser.fillDisk(free)
        for (const edit of [
          {},
          { password: true },
        ])
          expect(await add(worker, 'no space', edit)).toBe('DiskFull')
        expect(await worker.eval(() => workerModules.store.putDraft('form'))).toBe('DiskFull')
        // What is open can still be read.
        expect(await everything(worker)).toEqual(before)
        for (let i = 0; i < 3; i++)
          expect(await worker.eval(() => workerModules.store.open())).toBe('DiskFull')
        // It is not taken for a damaged one, and replaced.
        expect(await worker.eval(() => workerModules.store.replace())).toBe('DiskFull')

        browser.fillDisk(20_000)
        expect(await worker.eval(() => workerModules.store.open())).toBe('open')
        expect(await everything(worker)).toEqual(before)
      }
      expect(await begin(worker)).toEqual(saved(2))
      expect(await add(worker, 'space', { password: true })).toEqual(saved(3))
    })

    it('shows the second copy after a restart, changes nothing, and saves when there is space', async () => {
      const profile = profileFolder()
      const first = await start(kind, { profile })
      const { worker: before } = await openPage(first)
      await before.eval(() => workerModules.store.create('first'))
      await before.eval(() => workerModules.store.create('another vault'))
      await add(before, 'second')
      const all = await everything(before)
      await first.close()

      // With less, this Chrome does not always start.
      const browser = await start(kind, {
        profile,
        disk: 100,
        free: 600,
      })
      const { worker } = await openPage(browser, { opens: false })
      const saves = savesIn(browser.profile)
      for (const free of [600, 300, 30, 0]) {
        browser.fillDisk(free)
        expect(await worker.eval(() => workerModules.store.open())).toBe('DiskFull')
        expect(await worker.eval(() => workerModules.store.secondCopyNumbers())).toEqual([1, 2])
        expect(await worker.eval(() => workerModules.store.secondCopy())).toEqual(all.row)
        expect(await worker.eval(() => workerModules.store.secondCopy(3))).toBeNull()
      }
      expect(savesIn(browser.profile)).toEqual(saves)

      browser.fillDisk(20_000)
      expect(await worker.eval(() => workerModules.store.open())).toBe('open')
      expect(await everything(worker)).toEqual(all)
      expect(await begin(worker)).toEqual(saved(2))
      expect(await add(worker, 'space')).toEqual(saved(3))
      expect(await worker.eval(() => workerModules.store.secondCopy())).toMatchObject({ count: 3 })
    })

    it('never loses the last save in silence if the space goes in the middle of a save', async () => {
      const browser = await start(kind, { disk: 100 })
      const { worker } = await openPage(browser)
      await worker.eval(() => workerModules.store.create('first'))
      // The store does not see it coming.
      await worker.eval(() => {
        StorageManager.prototype.estimate = async () => ({})
      })
      let known = ['first']
      const results = new Set<unknown>()
      for (const free of [
        700,
        500,
        400,
        300,
        200,
        100,
        30,
        0,
        0,
        0,
      ]) {
        for (const edit of [
          {},
          { password: true },
        ]) {
          browser.fillDisk(free)
          const result = await add(worker, `${free}`, edit)
          results.add(typeof result === 'string'
            ? result
            : result.secondCopy)
          if (typeof result !== 'string')
            known = [...known, `${free}`]
          browser.fillDisk(20_000)
          expect(await worker.eval(() => workerModules.store.open())).toBe('open')

          const { verdict, row, copy } = await look(worker)
          if (verdict === 'missing') {
            // Chrome has emptied it. The user is asked, and the copy has everything.
            expect([kind, tested]).toEqual(['LevelDB', '157'])
            expect(copy!.names).toEqual(known)
            expect(await worker.eval(() => workerModules.store.settle('missing', 'copy'))).toMatchObject({ secondCopy: 'written' })
            known = (await look(worker)).row!.names
          }
          else {
            expect(row!.names).toEqual(known)
            expect(verdict).toBe(copy!.count === row!.count
              ? 'fine'
              : 'copyBehind')
            expect(await begin(worker)).toMatchObject({ secondCopy: 'written', oldCopyLeft: false })
          }
        }
      }
      expect(results).toContain('NotSaved')
      expect(results).toContain('written')
    })
  })
})
