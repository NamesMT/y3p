import type { FormResult, Forms, OpenForm } from '@local/app/drafts'
import type { Browser, Page } from '@local/browser-tests'
import type { DraftView, FormChanges } from '@local/ui'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { profileFolder, start } from './store-help'
import { closePages, codeOf, create, isLockedIn, isUnlockedIn, lock, names, openApp, openPopup, reached, SETUP_KEY, STEPS, stopAt, testWorker, unlock } from './vault-help'

// Forms as a page uses them, through `openForms`. Everything that is typed is invented.

declare global {
  // eslint-disable-next-line vars-on-top
  var forms: Forms
  // eslint-disable-next-line vars-on-top
  var form: OpenForm
  /** When `type` began, and what it typed last. */
  // eslint-disable-next-line vars-on-top
  var typing: { timer: number, last: number }
}

/** Forms for the vaults of a page of `vault-help.ts`. */
async function withForms(page: Promise<Page>): Promise<Page> {
  const opened = await page
  await opened.eval(() => void (globalThis.forms = modules.openForms(vaults)))
  return opened
}

const NEW = { name: 'Bank', secret: SETUP_KEY }

function addForm(page: Page, number: number, changes: FormChanges = {}) {
  return page.eval(async (number, changes) => void (globalThis.form = await forms.add(number, 'code', changes)), number, changes)
}
function editForm(page: Page, number: number, entry: string) {
  return page.eval(async (number, entry) => void (globalThis.form = await forms.edit(number, entry)), number, entry)
}
const change = (page: Page, changes: FormChanges) => page.eval(changes => form.change(changes), changes)
const save = (page: Page, changes: FormChanges) => page.eval(async changes => await form.save(changes), changes)
const isGone = (page: Page) => page.eval(() => form.begin.value === null)
const offered = (page: Page, number: number): Promise<DraftView[]> => page.eval(number => forms.drafts(number), number)
/** All that are saved, also those of open forms. */
const allDrafts = (page: Page, number: number): Promise<DraftView[]> => page.eval(number => vaults.run(number, 'listDrafts'), number)
const nameOf = (page: Page, number: number) => async () => (await offered(page, number)).map(({ name }) => name)

/** Opens a draft, and gives what is in it. */
function openDraft(page: Page, number: number, id: string): Promise<FormChanges> {
  return page.eval(async (number, id) => {
    globalThis.form = await forms.open(number, id)
    return form.begin.value!.changes
  }, number, id)
}

async function newEntry(page: Page, number: number, changes: FormChanges = NEW, kind: 'code' | 'password' = 'code'): Promise<string> {
  const saved = await page.eval(async (number, changes, kind) =>
    await (await forms.add(number, kind)).save(changes), number, changes, kind) as Extract<FormResult, { type: 'saved' }>
  return saved.id!
}

/** Of the password of an entry, the newest first. */
async function versions(page: Page, number: number, id: string): Promise<string[]> {
  const worker = await testWorker(page)
  const key = await page.eval(async number => (await modules.readKeys()).get(number)!.toHex(), number)
  return await worker.eval((number, key, id) => workerModules.store.versions(number, key, id), number, key, id)
}

/** Without a break, one key after the other: the name says how many milliseconds passed since the first one. */
async function type(page: Page): Promise<void> {
  await page.eval(() => {
    const start = performance.now()
    globalThis.typing = {
      last: 0,
      timer: setInterval(() => {
        typing.last = Math.round(performance.now() - start)
        form.change({
          name: String(typing.last),
          secret: 'A',
        })
      }, 40) as unknown as number,
    }
  })
  await new Promise(resolve => setTimeout(resolve, 1300))
}
const lastTyped = (page: Page) => page.eval(() => typing.last)

/** What the draft lacks of what was typed. In milliseconds. */
async function lost(page: Page, number: number, typed: number): Promise<number> {
  await expect.poll(async () => (await offered(page, number)).length).toBe(1)
  const [draft] = await offered(page, number)
  expect(await openDraft(page, number, draft!.id)).toEqual({ name: draft!.name, secret: 'A' })
  return typed - Number(draft!.name)
}
/** 500, and the time in which the worker writes it. */
const MOST = 700
/** 100, and the same. */
const MOST_IN_POPUP = 300

describe('one browser', () => {
  let browser: Browser
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: 'current' })
  })
  afterEach(closePages)
  afterAll(() => browser?.close())

  const openPage = (options?: Parameters<typeof openApp>[1]) => withForms(openApp(browser, options))

  /** Really hiding a page and showing it again would make it read its vaults again. */
  const pretend = (page: Page, state: DocumentVisibilityState) => page.eval((state) => {
    Object.defineProperty(document, 'visibilityState', { value: state, configurable: true })
    if (state === 'hidden')
      document.dispatchEvent(new Event('visibilitychange'))
  }, state)

  /** Two pages with the same open vault. */
  async function openTwo(options?: Parameters<typeof openApp>[1]) {
    const other = await openPage()
    // In front. A page that comes to the front reads its vaults again, which would mix up the steps.
    const page = await openPage(options)
    const number = await create(page, 'Home')
    await isUnlockedIn(other, number)
    return { page, other, number }
  }

  describe('while somebody types', () => {
    it('offers the draft after the page is closed', async () => {
      const { page, other, number } = await openTwo()
      await addForm(page, number)
      await type(page)
      const typed = await lastTyped(page)
      expect(await offered(other, number)).toEqual([])
      await page.close()
      expect(await lost(other, number, typed)).toBeLessThan(MOST)
    })

    it('offers nearly all of it after the popup is closed', async () => {
      const { page, other, number } = await openTwo()
      await page.eval(() => void (globalThis.forms = modules.openForms(vaults, modules.POPUP_DELAY)))
      await addForm(page, number)
      await type(page)
      const typed = await lastTyped(page)
      await page.close()
      expect(await lost(other, number, typed)).toBeLessThan(MOST_IN_POPUP)
    })

    it.each(['this page', 'another page'])('offers all of it after %s locks the vault, and drops it at once', async (who) => {
      const { page, other, number } = await openTwo()
      await addForm(page, number)
      await type(page)
      const typed = await lastTyped(page)
      if (who === 'this page') {
        expect(await page.eval((number) => {
          void vaults.lock(number)
          return form.begin.value
        }, number)).toBe(null)
      }
      else {
        await lock(other, number)
      }
      await isLockedIn(page, number)
      expect(await isGone(page)).toBe(true)
      expect(await codeOf(save(page, NEW))).toBe('NotOpen')
      await unlock(other, number)
      expect(await lost(other, number, typed)).toBeLessThanOrEqual(0)
    })

    it('offers it at once in another page if the vault is locked while the page is frozen', async () => {
      const { page, other, number } = await openTwo()
      await addForm(page, number)
      await type(page)
      const typed = await lastTyped(page)
      // Now the first one is hidden.
      await other.send('Page.bringToFront')
      await expect.poll(() => page.eval(() => document.visibilityState)).toBe('hidden')
      // Chrome freezes no page this soon after hiding it.
      await expect.poll(async () => Number((await allDrafts(other, number))[0]!.name)).toBeGreaterThanOrEqual(typed)
      await browser.freeze(page)
      expect(await offered(other, number)).toEqual([])
      await lock(other, number)
      await unlock(other, number)
      expect(await lost(other, number, typed)).toBeLessThanOrEqual(0)
    })

    it('gives the draft at once when the page is hidden', async () => {
      const page = await openPage()
      const number = await create(page, 'Home')
      await addForm(page, number)
      expect(await page.eval(async (number) => {
        form.change({ name: 'Typed' })
        Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true })
        document.dispatchEvent(new Event('visibilitychange'))
        return (await vaults.run(number, 'listDrafts')).map(({ name }) => name)
      }, number)).toEqual(['Typed'])
    })

    it('has a draft only while something is changed', async () => {
      const page = await openPage()
      const number = await create(page, 'Home')
      await addForm(page, number)
      await change(page, { name: 'B' })
      await expect.poll(() => allDrafts(page, number)).toHaveLength(1)
      await change(page, {})
      await expect.poll(() => allDrafts(page, number)).toEqual([])
      await change(page, { name: 'Ba' })
      await page.eval(() => form.discard())
      expect(await isGone(page)).toBe(true)
      expect(await allDrafts(page, number)).toEqual([])
    })
  })

  describe('at every step of saving a form', () => {
    it('the page is hidden: no draft is left, and the entry is there once', async () => {
      const { page, other, number } = await openTwo({ stops: true })
      for (const step of STEPS) {
        await addForm(page, number, { name: 'before' })
        const worker = await stopAt(page, step)
        const saving = save(page, { ...NEW, name: step })
        await reached(worker, step)
        // Whatever else the form says now
        await change(page, { ...NEW, name: 'late' })
        await pretend(page, 'hidden')
        // Nothing was refused, because nothing was given.
        await new Promise(resolve => setTimeout(resolve, 50))
        expect(await page.eval(() => form.isKept.value)).toBe(true)
        await worker.eval(() => vaultStops.goOn())
        expect(await saving, step).toMatchObject({ type: 'saved' })
        await change(page, { ...NEW, name: 'later' })
        await pretend(page, 'visible')
        expect(await isGone(page)).toBe(true)
        expect(await allDrafts(other, number), step).toEqual([])
        expect((await names(page, number)).filter(name => name === step)).toEqual([step])
      }
      expect(await names(page, number)).toHaveLength(STEPS.length)
    })

    it.each(['visible', 'hidden'] as const)('the vault is locked while the page is %s: there is the entry or the draft', async (state) => {
      const { page, other, number } = await openTwo({ stops: true })
      const results: unknown[] = []
      for (const step of STEPS) {
        await addForm(page, number, { name: 'before' })
        const worker = await stopAt(page, step)
        const saving = codeOf(save(page, { ...NEW, name: step }))
        await reached(worker, step)
        await pretend(page, state)
        await lock(other, number)
        await isLockedIn(page, number)
        expect(await isGone(page)).toBe(true)
        const result = await saving
        results.push(result)
        await pretend(page, 'visible')
        await unlock(other, number)
        await isUnlockedIn(page, number)
        const drafts = await offered(other, number)
        const isThere = (await names(other, number)).filter(name => name === step).length
        if (result === 'NotSaved') {
          expect([
            drafts.map(({ name }) => name),
            isThere,
          ], step).toEqual([
            [step],
            0,
          ])
          await other.eval((number, id) => forms.discard(number, id), number, drafts[0]!.id)
        }
        else {
          expect(result, step).toEqual({ type: 'saved', id: null })
          expect([drafts, isThere], step).toEqual([[], 1])
        }
      }
      expect(results[0]).toBe('NotSaved')
      expect(results.at(-1)).toEqual({ type: 'saved', id: null })
    }, 120_000)

    it('the vault is locked right after the click: everything is in the draft', async () => {
      const { page, other, number } = await openTwo()
      await addForm(page, number, { name: 'before' })
      const result = await codeOf(page.eval(async (number, changes) => {
        const saving = form.save(changes)
        void vaults.lock(number)
        return await saving
      }, number, NEW))
      expect(result).toBe('NotOpen')
      await unlock(other, number)
      expect(await names(other, number)).toEqual([])
      const [draft] = await offered(other, number)
      expect(await openDraft(other, number, draft!.id)).toEqual(NEW)
    })

    it('another vault is locked: the form stays if it was not saved, and a second try saves it once', async () => {
      const page = await openPage({ stops: true })
      const another = await create(page, 'Another')
      const number = await create(page, 'Home')
      await addForm(page, number)
      const worker = await stopAt(page, 'before the transaction')
      const saving = codeOf(save(page, NEW))
      await reached(worker, 'before the transaction')
      await lock(page, another)
      expect(await saving).toBe('NotSaved')
      expect(await page.eval(() => [form.begin.value !== null, form.isSaving.value])).toEqual([true, false])
      expect(await offered(page, number)).toEqual([])
      expect(await save(page, NEW)).toMatchObject({ type: 'saved' })
      expect(await names(page, number)).toEqual(['Bank'])
      expect(await allDrafts(page, number)).toEqual([])
    })

    it('a late draft of a saved form is refused', async () => {
      const page = await openPage({ stops: true })
      const number = await create(page, 'Home')
      const state = {
        draft: 'late',
        entry: null,
        kind: 'code',
        changes: NEW,
        start: null,
      } as const
      const put = () => codeOf(page.eval((number, state) => vaults.run(number, 'putDraft', state), number, state))
      const saveIt = () => page.eval((number, state) => vaults.run(number, 'saveForm', state), number, state)
      await put()
      const worker = await stopAt(page, 'before the transaction')
      const saving = saveIt()
      await reached(worker, 'before the transaction')
      expect(await put()).toBe('NoDraft')
      await worker.eval(() => vaultStops.goOn())
      await saving
      expect(await put()).toBe('NoDraft')
      expect(await codeOf(saveIt())).toBe('NoDraft')
      expect(await put()).toBe('NoDraft')
      expect(await allDrafts(page, number)).toEqual([])
    })
  })

  describe('in several pages', () => {
    it('keeps two drafts for one entry, and asks before the second replaces what the first saved', async () => {
      const { page, other, number } = await openTwo()
      const id = await newEntry(page, number)
      for (const [each, name] of [
        [page, 'One'],
        [other, 'Two'],
      ] as const) {
        await editForm(each, number, id)
        await change(each, { name })
      }
      // Chrome slows down the timers of the one that is hidden, in which nobody types.
      await expect.poll(() => allDrafts(page, number), { timeout: 5000 }).toHaveLength(2)
      await page.close()
      await other.close()
      const last = await openPage()
      await expect.poll(nameOf(last, number)).toHaveLength(2)
      const drafts = await offered(last, number)
      expect(drafts.map(({ name, isNew }) => ({ name, isNew })).toSorted((a, b) => a.name < b.name
        ? -1
        : 1)).toEqual([
        { name: 'One', isNew: false },
        { name: 'Two', isNew: false },
      ])
      const idOf = (name: string) => drafts.find(draft => draft.name === name)!.id
      expect(await openDraft(last, number, idOf('One'))).toEqual({ name: 'One' })
      expect(await save(last, { name: 'One' })).toEqual({ type: 'saved', id })
      expect(await openDraft(last, number, idOf('Two'))).toEqual({ name: 'Two' })
      expect(await save(last, { name: 'Two' })).toEqual({
        type: 'changedElsewhere',
        fields: [
          { key: 'name', mine: 'Two', theirs: 'One' },
        ],
      })
      expect(await last.eval(() => form.pick({ name: 'mine' }))).toEqual({ type: 'saved', id })
      expect(await names(last, number)).toEqual(['Two'])
      expect(await allDrafts(last, number)).toEqual([])
    })

    it('does not offer in the popup what is open in a page', async () => {
      const page = await openPage()
      const number = await create(page, 'Home')
      await addForm(page, number, { name: 'Typed' })
      const popup = await withForms(openPopup(browser))
      const [draft] = await allDrafts(popup, number)
      expect(draft).toMatchObject({ name: 'Typed', isNew: true, opens: true })
      expect(await offered(popup, number)).toEqual([])
      expect(await codeOf(openDraft(popup, number, draft!.id))).toBe('DraftOpen')
      expect(await codeOf(popup.eval((number, id) => forms.discard(number, id), number, draft!.id))).toBe('DraftOpen')
      await page.close()
      await expect.poll(nameOf(popup, number)).toEqual(['Typed'])
      await openDraft(popup, number, draft!.id)
      expect(await offered(popup, number)).toEqual([])
    })

    it('never overwrites a field without a question if two pages save it at once', async () => {
      const { page, other, number } = await openTwo()
      const id = await newEntry(page, number, { name: 'Shop', secret: 'first' }, 'password')
      for (let round = 0; round < 5; round++) {
        await editForm(page, number, id)
        await editForm(other, number, id)
        const results = await Promise.all([page, other].map((each, at) => save(each, { secret: `${round} of ${at}` })))
        expect(results.map(({ type }) => type).toSorted()).toEqual(['changedElsewhere', 'saved'])
        const [late, at] = results[0]!.type === 'saved'
          ? [other, 1]
          : [page, 0]
        expect(results[at]).toMatchObject({
          fields: [
            { key: 'secret', mine: `${round} of ${at}`, theirs: `${round} of ${1 - at}` },
          ],
        })
        await late.eval(() => form.discard())
        expect(await late.eval((number, id) => vaults.run(number, 'secret', id, 'password'), number, id)).toEqual({ text: `${round} of ${1 - at}` })
      }
    })

    it('keeps a copied password as a version if the user takes the saved one, and asks again if that fails', async () => {
      const { page, other, number } = await openTwo()
      const id = await newEntry(page, number, { name: 'Shop', secret: 'first' }, 'password')
      await editForm(page, number, id)
      await editForm(other, number, id)
      await save(other, { name: 'Theirs', secret: 'theirs' })
      const mine = {
        name: 'Mine',
        secret: 'copied',
        secretCopied: true,
        account: 'mine',
      }
      const asks = {
        type: 'changedElsewhere',
        fields: [
          { key: 'name' },
          { key: 'secret' },
        ],
      }
      expect(await save(page, mine)).toMatchObject(asks)
      const worker = await page.worker('vault')
      await worker.eval(() => {
        const { put } = IDBObjectStore.prototype
        IDBObjectStore.prototype.put = function (...args) {
          if (this.name !== 'vaults')
            return put.apply(this, args)
          IDBObjectStore.prototype.put = put
          throw new DOMException('No space', 'QuotaExceededError')
        }
      })
      const pick = () => page.eval(() => form.pick({ name: 'mine', secret: 'theirs' }))
      expect(await codeOf(pick())).toMatch(/NotSaved|DiskFull/)
      expect(await save(page, mine)).toMatchObject(asks)
      expect(await pick()).toEqual({ type: 'saved', id })
      expect((await page.eval(number => vaults.entries(number).value, number))[0]).toMatchObject({ name: 'Mine', account: 'mine' })
      expect(await versions(page, number, id)).toEqual(['theirs', 'copied', 'theirs', 'first'])
    })

    it('keeps a password as a version too if it was still being copied at the click on Save', async () => {
      const { page, other, number } = await openTwo()
      const id = await newEntry(page, number, { name: 'Shop', secret: 'first' }, 'password')
      await editForm(page, number, id)
      await editForm(other, number, id)
      await save(other, { secret: 'theirs' })
      expect(await page.eval(async () => {
        const { run } = vaults
        const drafts: unknown[] = []
        vaults.run = ((...args: any[]) => {
          if (args[1] === 'putDraft')
            drafts.push(args[2].changes)
          return (run as any)(...args)
        }) as typeof run
        const changes = { secret: 'generated', secretCopied: false }
        form.change(changes)
        const begun = Promise.withResolvers<void>()
        const written = Promise.withResolvers<void>()
        navigator.clipboard.writeText = () => {
          begun.resolve()
          return written.promise
        }
        const copying = form.copy('generated')
        await begun.promise
        const saving = form.save(changes)
        written.resolve()
        return [await copying, (await saving).type, drafts]
      })).toEqual([
        true,
        'changedElsewhere',
        [
          { secret: 'generated', secretCopied: false },
          { secret: 'generated', secretCopied: true },
          { secret: 'generated', secretCopied: true },
        ],
      ])
      expect(await page.eval(() => form.pick({ secret: 'theirs' }))).toEqual({ type: 'saved', id })
      expect(await versions(page, number, id)).toEqual([
        'theirs',
        'generated',
        'theirs',
        'first',
      ])
    })
  })

  describe('what nobody typed', () => {
    it('is in a draft before the form of a scanned code is there', async () => {
      const page = await openPage()
      const number = await create(page, 'Home')
      expect(await page.eval(async (number, changes) => {
        await forms.add(number, 'code', changes)
        return (await vaults.run(number, 'listDrafts')).map(({ name }) => name)
      }, number, NEW)).toEqual(['Bank'])
      await page.eval(() => {
        const { run } = vaults
        vaults.run = ((...args: unknown[]) => args[1] === 'putDraft'
          ? Promise.reject(new Error('Invented'))
          : (run as any)(...args)) as typeof run
      })
      await expect(addForm(page, number, NEW)).rejects.toThrow('Invented')
    })

    it('is in a draft at once if it was generated, also if another vault is locked in that moment', async () => {
      const page = await openPage()
      const another = await create(page, 'Another')
      const number = await create(page, 'Home')
      await addForm(page, number)
      expect(await page.eval(async (number, another) => {
        form.change({ secret: 'generated', secretCopied: false })
        const first = await vaults.run(number, 'listDrafts')
        form.change({ secret: 'another', secretCopied: false })
        await vaults.lock(another)
        return first.length
      }, number, another)).toBe(1)
      await page.eval(() => form.change({ secret: 'last', secretCopied: false }))
      expect(await page.eval(() => form.isKept.value)).toBe(true)
      const [draft] = await allDrafts(page, number)
      await page.close()
      const later = await openPage()
      expect(await openDraft(later, number, draft!.id)).toEqual({ secret: 'last', secretCopied: false })
    })

    it('is in a draft before a generated password is copied, which then counts as copied', async () => {
      const { page, other, number } = await openTwo()
      await page.eval(async (number) => {
        globalThis.form = await forms.add(number, 'password')
        const { clipboard } = navigator
        clipboard.writeText = async (text) => {
          const drafts = await vaults.run(number, 'listDrafts')
          document.title = `${text}, ${drafts.length}`
          await new Promise(() => {})
        }
        form.change({ name: 'Shop', secret: 'generated', secretCopied: false })
        void form.copy('generated')
      }, number)
      await expect.poll(() => page.eval(() => document.title)).toBe('generated, 1')
      // The form never hears that it was copied.
      await lock(other, number)
      await unlock(other, number)
      const [draft] = await offered(other, number)
      expect(await openDraft(other, number, draft!.id)).toEqual({ name: 'Shop', secret: 'generated', secretCopied: true })
    })

    it('is not copied if it could not be kept, and the page says that it is not kept', async () => {
      const page = await openPage()
      const number = await create(page, 'Home')
      const worker = await page.worker('vault')
      await worker.eval(() => {
        const { put } = IDBObjectStore.prototype
        IDBObjectStore.prototype.put = function (...args) {
          if (this.name === 'drafts' && !('works' in globalThis))
            throw new DOMException('Invented', 'DataError')
          return put.apply(this, args)
        }
      })
      expect(await page.eval(async (number) => {
        globalThis.form = await forms.add(number, 'password')
        navigator.clipboard.writeText = async () => void (document.title = 'copied')
        form.change({ secret: 'generated', secretCopied: false })
        return [await form.copy('generated'), form.isKept.value, document.title]
      }, number)).toEqual([false, false, 'y3p tests'])
      await worker.eval(() => void Object.assign(globalThis, { works: true }))
      expect(await page.eval(async () => [
        await form.copy('another'),
        await form.copy('generated'),
        form.isKept.value,
        document.title,
      ])).toEqual([false, true, true, 'copied'])
    })

    it('stays not copied in the draft if the clipboard refuses', async () => {
      const { page, other, number } = await openTwo()
      expect(await page.eval(async (number) => {
        globalThis.form = await forms.add(number, 'password')
        navigator.clipboard.writeText = () => Promise.reject(new Error('Invented'))
        form.change({ secret: 'generated', secretCopied: false })
        return await form.copy('generated')
      }, number)).toBe(false)
      await lock(page, number)
      await unlock(other, number)
      const [draft] = await offered(other, number)
      expect(await openDraft(other, number, draft!.id)).toEqual({ secret: 'generated', secretCopied: false })
    })

    it('has a copied password in the earlier versions if another one was generated after it', async () => {
      const page = await openPage()
      const number = await create(page, 'Home')
      const id = await newEntry(page, number, { name: 'Shop', secret: 'old' }, 'password')
      await editForm(page, number, id)
      await change(page, { secret: 'one', secretCopied: false })
      await page.send('Page.bringToFront')
      expect(await page.eval(() => form.copy('one'))).toBe(true)
      await change(page, { secret: 'one', secretCopied: true })
      await change(page, {
        copied: ['one'],
        secret: 'two',
        secretCopied: false,
      })
      await save(page, {
        copied: ['one'],
        secret: 'two',
        secretCopied: false,
      })
      expect(await versions(page, number, id)).toEqual(['two', 'one', 'old'])
    })
  })
})

describe('after a crash', () => {
  /** A browser with a page and an open vault, whose profile stays. */
  async function prepare() {
    const profile = profileFolder()
    const browser = await start('SQLite', { profile })
    const page = await withForms(openApp(browser, { stops: true }))
    const number = await create(page, 'Home')
    return { profile, browser, page, number }
  }
  async function again(profile: string, number: number): Promise<Page> {
    const page = await withForms(openApp(await start('SQLite', { profile })))
    await unlock(page, number)
    return page
  }

  it('offers what was typed until shortly before it', async () => {
    const { profile, browser, page, number } = await prepare()
    await addForm(page, number)
    await type(page)
    const typed = await lastTyped(page)
    await browser.kill()
    expect(await lost(await again(profile, number), number, typed)).toBeLessThan(MOST)
  })

  it('does not offer the draft of a form that was just saved', async () => {
    const { profile, browser, page, number } = await prepare()
    await addForm(page, number, NEW)
    const worker = await stopAt(page, 'after the transaction')
    void save(page, NEW).catch(() => {})
    await reached(worker, 'after the transaction')
    await browser.kill()
    const later = await again(profile, number)
    expect(await offered(later, number)).toEqual([])
    expect(await names(later, number)).toEqual(['Bank'])
  })
})
