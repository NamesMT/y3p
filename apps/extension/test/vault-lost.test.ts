import type { Page } from '@local/browser-tests'
import { rmSync } from 'node:fs'
import path from 'node:path'
import { hasSmallDisks } from '@local/browser-tests'
import { describe, expect, it } from 'vitest'
import { profileFolder, start } from './store-help'
import { add, codeOf, create, names, openApp, PASSWORD, problems, putDraft, reached, saveForm, STEPS, stopAt, unlock, views } from './vault-help'

// What a page knows and says after a save whose worker was ended, and with a damaged database or a full disk.

describe.each(['SQLite', 'LevelDB'] as const)('with %s', (kind) => {
  // One worker has all vaults of a page, and locking one ends it.
  describe('a vault is locked while another is saved', () => {
    async function prepare() {
      const browser = await start(kind)
      const page = await openApp(browser, { stops: true })
      const locked = await create(page, 'Locked')
      const number = await create(page, 'Home')
      await add(page, number, 'first')
      return { browser, page, locked, number }
    }

    /** Runs until the step, and then locks the other vault. */
    async function lockAt<T>(page: Page, locked: number, step: string, run: () => Promise<T>): Promise<T | string> {
      const worker = await stopAt(page, step)
      const running = codeOf(run())
      await reached(worker, step)
      await page.eval(number => vaults.lock(number), locked)
      // The list stays on the screen meanwhile.
      const open = (await views(page)).filter(({ open }) => open)
      expect(open.map(({ name }) => name), step).toEqual(['Home'])
      return await running
    }

    it('saves a form once, whatever the step, and says so, also to the other pages', async () => {
      const { browser, page, locked, number } = await prepare()
      const other = await openApp(browser)
      const results: unknown[] = []
      for (const step of STEPS) {
        await putDraft(page, number, step)
        const before = await names(page, number)
        const result = await lockAt(page, locked, step, () => saveForm(page, number, step))
        results.push(result)
        expect([null, 'NotSaved'], step).toContain(result)
        expect(await names(page, number), step).toEqual(result
          ? before
          : [...before, step].sort())
        await expect.poll(() => names(other, number), { message: step }).toEqual(await names(page, number))
        // The form stays, and the user tries again.
        if (result)
          await saveForm(page, number, step)
        else
          expect(await codeOf(saveForm(page, number, step)), step).toBe('NoDraft')
        expect(await names(page, number), step).toEqual([...before, step].sort())
        expect(await unlock(page, locked)).toEqual({ type: 'open' })
      }
      expect(results.slice(0, 3)).toEqual(['NotSaved', 'NotSaved', 'NotSaved'])
      expect(results.slice(4)).toEqual([null, null, null])
      expect(await problems(page)).toEqual([])
    }, 120_000)

    it('knows whether the password was changed', async () => {
      const { page, locked, number } = await prepare()
      let password = PASSWORD
      for (const step of STEPS) {
        const next = `password until ${step}`
        const result = await lockAt(page, locked, step, () =>
          page.eval((number, next) => vaults.run(number, 'changePassword', modules.toUtf8(next)), number, next))
        expect([null, 'NotSaved'], step).toContain(result)
        if (!result)
          password = next
        await page.eval(number => vaults.lock(number), number)
        expect(await unlock(page, number, result ? next : PASSWORD), step).toMatchObject({ type: 'wrong' })
        expect(await unlock(page, number, password), step).toEqual({ type: 'open' })
        await unlock(page, locked)
      }
      expect(password).toBe(`password until ${STEPS.at(-1)}`)
      expect(await names(page, number)).toEqual(['first'])
    }, 120_000)
  })

  it('knows it too for the vault that is locked itself', async () => {
    const page = await openApp(await start(kind), { stops: true })
    const number = await create(page, 'Home')
    for (const [step, expected] of [
      ['before the transaction', 'NotSaved'],
      ['after the transaction', null],
    ] as const) {
      await putDraft(page, number, step)
      const worker = await stopAt(page, step)
      const saving = codeOf(saveForm(page, number, step))
      await reached(worker, step)
      await page.eval(number => vaults.lock(number), number)
      expect(await saving).toBe(expected)
      expect(await views(page)).toMatchObject([
        { open: false },
      ])
      await unlock(page, number)
    }
    expect(await names(page, number)).toEqual(['after the transaction'])
  })

  it('gives a code that was asked for before the worker ended, and does not know of other changes', async () => {
    const browser = await start(kind)
    const page = await openApp(browser, { stops: true })
    const locked = await create(page, 'Locked')
    const number = await create(page, 'Home')
    const id = await add(page, number, 'first')
    const another = await openApp(browser)
    const worker = await stopAt(page, 'after the transaction')
    const renaming = codeOf(page.eval(number => vaults.run(number, 'renameVault', 'New name'), number))
    await reached(worker, 'after the transaction')
    // These wait for it.
    const code = page.eval((number, id) => vaults.run(number, 'code', id), number, id)
    const other = codeOf(page.eval(number => vaults.run(number, 'renameVault', 'No'), locked))
    await page.eval(number => vaults.lock(number), locked)
    expect(await renaming).toBe('NotKnown')
    expect((await views(page)).map(({ name }) => name)).toEqual([null, 'New name'])
    await expect.poll(async () => (await views(another)).at(-1)!.name).toBe('New name')
    expect(await code).toMatchObject({
      code: expect.stringMatching(/^\d{6}$/),
    })
    expect(['NotKnown', null, undefined]).toContain(await other)
  })

  describe('after damage', () => {
    /** A profile with a vault of two saves, closed. */
    async function prepare(): Promise<string> {
      const profile = profileFolder()
      const browser = await start(kind, { profile })
      const page = await openApp(browser)
      await add(page, await create(page, 'Home'), 'first')
      await browser.close()
      return profile
    }

    it('opens no vault that the user has to choose for first', async () => {
      const profile = await prepare()
      rmSync(path.join(profile, 'Default/IndexedDB'), { recursive: true })
      const browser = await start(kind, { profile })
      const page = await openApp(browser)
      const verdict = { type: 'verdict', number: 1, verdict: 'missing' }
      expect(await problems(page)).toEqual([verdict])
      expect(await views(page)).toMatchObject([
        { number: 1, open: false },
      ])
      expect(await unlock(page, 1)).toEqual({ type: 'problem', verdict: 'missing' })
      // Its number is not used for another one.
      expect(await create(page, 'Next')).toBe(2)
      expect(await problems(page)).toEqual([verdict])
    })

    it('knows of a vault that only a mark still has', async () => {
      const profile = await prepare()
      for (const folder of ['IndexedDB', 'File System'])
        rmSync(path.join(profile, 'Default', folder), { recursive: true })
      const page = await openApp(await start(kind, { profile }))
      expect(await problems(page)).toEqual([
        { type: 'verdict', number: 1, verdict: 'missing' },
      ])
      expect(await create(page, 'Next')).toBe(2)
    })

    it('closes a vault whose database goes back while it is open', async () => {
      const page = await openApp(await start(kind))
      const number = await create(page, 'Home')
      await putDraft(page, number, 'form')
      // As if the database had lost the last save: the mark knows of one more.
      await page.eval(async (name) => {
        const { [name]: mark } = await chrome.storage.local.get<Record<string, { count: number }>>(name)
        await chrome.storage.local.set({
          [name]: { ...mark, count: mark!.count + 1 },
        })
      }, `mark-${number}`)
      expect(await codeOf(saveForm(page, number, 'form'))).toBe('olderThanMark')
      expect(await views(page)).toMatchObject([
        { open: false },
      ])
      expect(await problems(page)).toEqual([
        { type: 'verdict', number, verdict: 'olderThanMark' },
      ])
      expect(await unlock(page, number)).toEqual({ type: 'problem', verdict: 'olderThanMark' })
    })
  })

  it.runIf(hasSmallDisks())('shows codes on a full disk, changes nothing, and saves when there is space', async () => {
    const profile = profileFolder()
    const first = await start(kind, { profile })
    const before = await openApp(first)
    const id = await add(before, await create(before, 'Home'), 'first')
    await create(before, 'Without a copy')
    await first.close()

    const browser = await start(kind, { profile, disk: 100, free: 600 })
    const page = await openApp(browser)
    expect(await problems(page)).toEqual([
      { type: 'diskFull' },
    ])
    expect(await unlock(page, 1)).toEqual({ type: 'open' })
    expect(await views(page)).toMatchObject([
      { name: 'Home', open: true, readOnly: true },
      { open: false },
    ])
    expect(await page.eval(id => vaults.run(1, 'code', id), id)).toMatchObject({
      code: expect.stringMatching(/^\d{6}$/),
    })
    expect(await codeOf(page.eval(() => vaults.run(1, 'renameVault', 'No')))).toBe('DiskFull')
    expect(await codeOf(create(page, 'No'))).toBe('DiskFull')

    // Without a second copy, only the mark tells of it.
    // Chrome's own files have taken some of the space since the start, and the mark needs a little.
    browser.fillDisk(600)
    await page.eval(async () => {
      const folder = await navigator.storage.getDirectory()
      for (const file of ['vault-2.a', 'vault-2.b'])
        await folder.removeEntry(file).catch(() => {})
      const { 'mark-1': mark } = await chrome.storage.local.get<Record<string, { count: number }>>('mark-1')
      await chrome.storage.local.set({
        'mark-1': { ...mark, count: mark!.count + 1 },
      })
    })
    const again = await openApp(browser)
    expect(await problems(again)).toEqual([
      { type: 'diskFull' },
      { type: 'lacksLast', number: 1 },
      { type: 'notShown', number: 2 },
    ])
    expect(await codeOf(unlock(again, 2))).toBe('DiskFull')

    await page.eval(async () => {
      const { 'mark-1': mark } = await chrome.storage.local.get<Record<string, { count: number }>>('mark-1')
      await chrome.storage.local.set({
        'mark-1': { ...mark, count: mark!.count - 1 },
      })
    })
    browser.fillDisk(20_000)
    // Also in the page that had only the second copy
    await page.eval(() => vaults.run(1, 'renameVault', 'Home again'))
    const later = await openApp(browser)
    expect(await problems(later)).toEqual([])
    expect(await views(later)).toMatchObject([
      { name: 'Home again', open: true, readOnly: false },
      { open: false },
    ])
    await add(later, 1, 'second')
    expect(await names(later, 1)).toEqual(['first', 'second'])
  })

  it.runIf(hasSmallDisks())('goes on showing codes if the disk fills up while a page is open', async () => {
    const browser = await start(kind, { disk: 100 })
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    const id = await add(page, number, 'first')
    await putDraft(page, number, 'second')
    browser.fillDisk(0)
    expect(await codeOf(saveForm(page, number, 'second'))).toBe('DiskFull')
    expect(await page.eval((number, id) => vaults.run(number, 'code', id), number, id)).toMatchObject({
      code: expect.any(String),
    })
    expect(await names(page, number)).toEqual(['first'])
    browser.fillDisk(20_000)
    await saveForm(page, number, 'second')
    expect(await names(page, number)).toEqual(['first', 'second'])
  })
})
