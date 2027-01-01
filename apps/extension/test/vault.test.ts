import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { add, changePassword, closePages, codeOf, create, names, openApp, PASSWORD, problems, putDraft, reached, ready, saveForm, STEPS, stopAt, unlock, vaultWorker, views } from './vault-help'

// The vaults as a page uses them, in the test build. What the store does is in `store*.test.ts`, and what
// happens to a save whose worker is ended, or to a damaged or full disk, in `vault-lost.test.ts`.

const NOTHING = { state: 'none', kitSaved: false }

describe('one browser', () => {
  let browser: Browser
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: 'current' })
  })
  afterEach(closePages)
  afterAll(() => browser?.close())

  it('makes a vault, which is open then, and shows it to the other pages', async () => {
    const other = await openApp(browser)
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    const view = {
      number,
      name: 'Home',
      open: true,
      readOnly: false,
      removed: false,
      backup: NOTHING,
      trashDue: 0,
      newAccess: null,
      hasPasskey: false,
      sync: null,
    }
    expect((await views(page)).at(-1)).toEqual(view)
    expect(await problems(page)).toEqual([])
    // It opens there too if that page hears of the key after the vault was saved.
    await expect.poll(async () => (await views(other)).at(-1)).toBeOneOf([
      { ...view, name: null, open: false },
      view,
    ])
    // A page that opens now finds the key.
    expect((await views(await openApp(browser))).at(-1)).toEqual(view)
  })

  it('shows an entry without its secret, and gives the code and the secret when asked', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    const id = await add(page, number, 'GitHub')
    const entries = await page.eval(number => vaults.entries(number).value, number)
    expect(entries).toEqual([
      {
        id,
        kind: 'code',
        name: 'GitHub',
        account: null,
        icon: null,
        hue: null,
        websites: [],
        expiresOn: null,
        inTrashSince: null,
        conflicts: [],
        canEdit: true,
        locked: false,
        partlyLocked: false,
        sealed: [],
        sitePasskey: null,
        hasPassword: false,
        hasRecoveryCodes: false,
        period: 30,
        codeBeside: false,
        changed: {
          at: expect.any(Number),
          device: 'Laptop',
        },
      },
    ])
    expect(Math.abs(entries[0]!.changed!.at - Date.now())).toBeLessThan(20_000)

    const shown = await page.eval((number, id) => vaults.run(number, 'code', id), number, id) as { code: string, until: number }
    expect(shown.code).toMatch(/^\d{6}$/)
    expect(shown.until % 30_000).toBe(0)
    expect(shown.until - Date.now()).toBeGreaterThan(-2000)
    expect(shown.until - Date.now()).toBeLessThanOrEqual(30_000)
    expect(await page.eval((number, id) => vaults.run(number, 'secret', id, 'otp'), number, id)).toEqual({ text: 'A4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYH' })
    expect(await codeOf(page.eval((number, id) => vaults.run(number, 'secret', id, 'notes'), number, id))).toBe('NotFound')
  })

  it('puts entries in the trash and takes them back, and renames the vault', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    const ids = [await add(page, number, 'a'), await add(page, number, 'b')]
    await page.eval((number, ids) => vaults.run(number, 'trash', ids), number, ids)
    expect(await names(page, number)).toEqual([])
    expect(await names(page, number, { trash: true })).toEqual(['a', 'b'])
    await page.eval((number, ids) => vaults.run(number, 'restore', ids), number, ids)
    expect(await names(page, number)).toEqual(['a', 'b'])
    // All of them or none
    expect(await codeOf(page.eval((number, ids) => vaults.run(number, 'trash', ids), number, [
      ...ids,
      '00'.repeat(16),
    ]))).toBe('NotFound')
    expect(await names(page, number)).toEqual(['a', 'b'])
    await page.eval(number => vaults.run(number, 'renameVault', 'Work'), number)
    expect((await views(page)).at(-1)!.name).toBe('Work')
    expect(await names(await openApp(browser), number)).toEqual(['a', 'b'])
  })

  it('never saves a form without a draft, so none twice', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    expect(await codeOf(saveForm(page, number, 'none'))).toBe('NoDraft')
    await add(page, number, 'once')
    expect(await codeOf(saveForm(page, number, 'once'))).toBe('NoDraft')
    expect(await names(page, number)).toEqual(['once'])
  })

  it('unlocks with the password, and counts the wrong ones', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await add(page, number, 'GitHub')
    await page.eval(number => vaults.lock(number), number)
    expect((await views(page)).at(-1)).toMatchObject({ name: null, open: false })
    expect(await names(page, number)).toEqual([])
    expect(await codeOf(page.eval(number => vaults.run(number, 'renameVault', 'No'), number))).toBe('NotOpen')
    // Also not in a page that opens now
    expect((await views(await openApp(browser))).at(-1)).toMatchObject({ number, open: false })

    expect(await unlock(page, number, 'another password')).toEqual({ type: 'wrong', tries: 1, wait: 0 })
    expect(await unlock(page, number, 'abc')).toEqual({ type: 'wrong', tries: 2, wait: 0 })
    expect(await unlock(page, number)).toEqual({ type: 'open' })
    expect(await names(page, number)).toEqual(['GitHub'])
    await page.eval(number => vaults.lock(number), number)
    expect(await unlock(page, number, 'another password')).toEqual({ type: 'wrong', tries: 1, wait: 0 })
  })

  it('does not open a vault that is locked while it opens', async () => {
    const page = await openApp(browser, { stops: true })
    const number = await create(page, 'Home')
    await page.eval(number => vaults.lock(number), number)
    const worker = await stopAt(page, 'after comparing')
    const unlocking = codeOf(unlock(page, number))
    // The other worker that hashes has no stop.
    await reached(worker, 'after comparing')
    await page.eval(number => vaults.lock(number), number)
    expect(await unlocking).toBe('NotOpen')
    expect((await views(page)).at(-1)).toMatchObject({ number, open: false })
    expect((await views(await openApp(browser))).at(-1)).toMatchObject({ number, open: false })
  })

  it('wipes the password in the page', async () => {
    const page = await openApp(browser)
    const left = await page.eval(async (text) => {
      const password = modules.toUtf8(text)
      const number = await vaults.create({ name: 'Home', device: 'Laptop', password })
      const typed = {
        password: modules.toUtf8(text),
      }
      await vaults.unlock(number, typed, 30)
      const next = modules.toUtf8('the next password')
      await vaults.run(number, 'changePassword', {
        password: modules.toUtf8(text),
      }, next)
      // Too early after wrong ones, so no worker gets it.
      await vaults.lock(number)
      await chrome.storage.local.set({ [`tries-${number}`]: 10 })
      const early = {
        password: modules.toUtf8(text),
      }
      const { type } = await vaults.unlock(number, early, 30)
      if (type !== 'wait')
        throw new Error(type)
      return [
        password,
        typed.password,
        next,
        early.password,
      ].map(bytes => bytes.length > 0 && bytes.some(Boolean))
    }, PASSWORD)
    expect(left).toEqual([false, false, false, false])
  })

  it('wipes its key of a vault that is locked', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await page.eval(number => vaults.lock(number), number)
    const left = await page.eval(async (number, text) => {
      const { storage: { session } } = chrome
      const set = session.set.bind(session)
      let key!: Uint8Array
      session.set = (async (values: Record<string, { key: Uint8Array }>) => {
        key = values[`open-${number}`]!.key
        await set(values)
      }) as unknown as typeof set
      await vaults.unlock(number, {
        password: modules.toUtf8(text),
      }, 30)
      session.set = set
      const before = key.some(Boolean)
      vaults.lock(number)
      return [
        key.length,
        before,
        key.some(Boolean),
      ]
    }, number, PASSWORD)
    expect(left).toEqual([32, true, false])
  })

  it('gives the number of a new vault also if its key cannot be kept for the other pages', async () => {
    const page = await openApp(browser)
    const before = (await views(page)).length
    await page.eval(() => {
      const { storage: { session } } = chrome
      const set = session.set.bind(session)
      session.set = async () => {
        session.set = set
        throw new Error('No space')
      }
    })
    const number = await create(page, 'Home')
    expect((await views(page)).slice(before)).toMatchObject([
      { number, name: 'Home', open: true },
    ])
  })

  it('keeps the key of "Every time" in its page, and only the time outside', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await page.eval(number => vaults.lock(number), number)
    await page.eval(async (number, password) =>
      await vaults.unlock(number, {
        password: modules.toUtf8(password),
      }, 'everyTime'), number, PASSWORD)
    expect((await views(page)).at(-1)).toMatchObject({ number, open: true })
    const stored = await page.eval(async number => Object.entries(await chrome.storage.session.get<Record<string, { until: number }>>(null))
      .filter(([name]) => name.startsWith(`open-${number}`) || name.startsWith(`own-${number}`)), number)
    expect(stored).toEqual([
      [
        expect.stringMatching(new RegExp(`^own-${number}-[0-9a-f]{32}$`)),
        {
          until: expect.any(Number),
        },
      ],
    ])
    expect(Math.abs(stored[0]![1].until - Date.now() - 300_000)).toBeLessThan(20_000)
    expect((await views(await openApp(browser))).at(-1)).toMatchObject({ number, open: false })

    // The worker is replaced, and gets the key from the page.
    const another = await create(page, 'Another')
    await page.eval(number => vaults.lock(number), another)
    await add(page, number, 'still open')
    expect(await names(page, number)).toEqual(['still open'])
  })

  it('does not open a vault whose time is over', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await page.eval(async (number) => {
      const name = `open-${number}`
      const { [name]: value } = await chrome.storage.session.get<Record<string, { key: ArrayBuffer }>>(name)
      await chrome.storage.session.set({
        [name]: {
          key: new Uint8Array(value!.key),
          until: Date.now() - 1,
        },
      })
    }, number)
    expect((await views(await openApp(browser))).at(-1)).toMatchObject({ number, open: false })
  })

  it('opens with a normal kit, after which a new password is due, and with a strict one', async () => {
    const page = await openApp(browser)
    await page.eval(() => void modules.startTestWorker())
    const worker = await page.worker('tests')
    await vi.waitFor(async () => expect(await worker.eval(() => 'workerModules' in globalThis)).toBe(true))
    await worker.eval(() => workerModules.store.open())
    const [normal, strict] = await worker.eval(async password => [
      await workerModules.store.createWithKit('normal', password),
      await workerModules.store.createWithKit('strict', password),
    ], PASSWORD)
    const availableToFill = () => page.eval(async number => (await modules.readKeys()).has(number), normal!.number)
    const writer = await openApp(browser)
    await writer.eval(({ number, code }) => {
      const attempt = new AbortController()
      const store = chrome.storage.session
      const set = store.set.bind(store)
      store.set = async (items) => {
        await set(items)
        if ('beat' in items) {
          attempt.abort()
          document.title = 'cancelled'
          await new Promise(() => {})
        }
      }
      void vaults.unlock(number, {
        kit: modules.toUtf8(code),
      }, 30, attempt.signal)
    }, normal!)
    await expect.poll(() => writer.eval(() => document.title), { timeout: 15_000 }).toBe('cancelled')
    await writer.close()
    expect(await availableToFill()).toBe(false)

    const byKit = (number: number, kit: string, password?: string) => codeOf(page.eval((number, kit, password) => vaults.unlock(number, {
      kit: modules.toUtf8(kit),
      ...(password && {
        password: modules.toUtf8(password),
      }),
    }, 30), number, kit, password))

    expect(await byKit(normal!.number, normal!.code.replace(/.$/, last => last === '2'
      ? '3'
      : '2'))).toBe('TypingMistake')
    expect(await byKit(normal!.number, strict!.code, PASSWORD)).toEqual({ type: 'wrong', tries: 1, wait: 0 })
    expect(await byKit(normal!.number, normal!.code)).toEqual({ type: 'newPassword' })
    expect(await availableToFill()).toBe(false)
    await page.eval(number => vaults.resetPassword(number, modules.toUtf8('the next password')), normal!.number)
    expect(await availableToFill()).toBe(true)
    expect(await byKit(strict!.number, strict!.code)).toBe('InvalidValue')
    expect(await byKit(strict!.number, strict!.code, PASSWORD)).toEqual({ type: 'open' })
    expect((await views(page)).slice(-2).map(({ name }) => name)).toEqual(['With a normal kit', 'With a strict kit'])
  })

  it('leaves one worker after unlocking, without the memory for hashing', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await page.eval(number => vaults.lock(number), number)
    await unlock(page, number)
    await expect.poll(() => page.workers('vault').length).toBe(1)
    const worker = await vaultWorker(page)
    /** In MiB, of all WebAssembly in the worker. */
    const memory = async () => {
      const { result: prototype } = await worker.send('Runtime.evaluate', { expression: 'WebAssembly.Memory.prototype' })
      const { objects } = await worker.send('Runtime.queryObjects', { prototypeObjectId: prototype.objectId })
      const { result } = await worker.send('Runtime.callFunctionOn', {
        objectId: objects.objectId,
        functionDeclaration: 'function () { return this.reduce((sum, { buffer }) => sum + buffer.byteLength, 0) }',
        returnByValue: true,
      })
      return result.value / 1024 ** 2
    }
    expect(await memory()).toBeGreaterThan(0)
    expect(await memory()).toBeLessThan(16)
    // The control: this one hashes in the worker of the page.
    await changePassword(page, number, 'the next password')
    expect(await memory()).toBeGreaterThan(64)
  })

  it('has every change of two pages that save at once, and both show the same', async () => {
    const pages = [await openApp(browser)]
    const number = await create(pages[0]!, 'Home')
    pages.push(await openApp(browser))
    const wanted = pages.flatMap((_, page) => Array.from({ length: 10 }, (_, i) => `${page}-${i}`))
    await Promise.all(pages.map(async (page, index) => {
      const own = wanted.filter(name => name.startsWith(`${index}-`))
      for (const name of own)
        await putDraft(page, number, name)
      // Without waiting for each answer
      await Promise.all(own.map(name => saveForm(page, number, name)))
    }))
    for (const page of [...pages, await openApp(browser)])
      await expect.poll(() => names(page, number)).toEqual(wanted)
  })

  it('starts from what is saved when another page was faster, although it has not heard of that', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    const deaf = await openApp(browser, { isDeaf: true })
    await add(page, number, 'first')
    await add(deaf, number, 'second')
    expect(await names(deaf, number)).toEqual(['first', 'second'])

    // Its list is right even if its own change is refused.
    await add(page, number, 'third')
    expect(await codeOf(deaf.eval(number => vaults.run(number, 'trash', [
      '00'.repeat(16),
    ]), number))).toBe('NotFound')
    expect(await names(deaf, number)).toEqual(['first', 'second', 'third'])
  })

  it('saves nothing and keeps nobody waiting if the mark cannot be read', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await putDraft(page, number, 'first')
    await page.eval(() => {
      const { storage: { local } } = chrome
      const get = local.get.bind(local)
      local.get = (async (name: string | string[]) => {
        if (typeof name !== 'string' || !name.startsWith('mark-'))
          return await get(name)
        local.get = get
        throw new Error('Broken')
      }) as unknown as typeof get
    })
    expect(await codeOf(saveForm(page, number, 'first'))).toBe('Unknown')
    await saveForm(page, number, 'first')
    expect(await names(page, number)).toEqual(['first'])
  })

  it('shows the state before or after a save to a page that opens during it, whatever the step', async () => {
    const page = await openApp(browser, { stops: true })
    const number = await create(page, 'Home')
    for (const step of STEPS) {
      await putDraft(page, number, step)
      const worker = await stopAt(page, step)
      const saving = saveForm(page, number, step)
      await reached(worker, step)
      const other = await openApp(browser, { waits: false })
      // It waits for the lock of the vault, but not until the time is over.
      await new Promise(resolve => setTimeout(resolve, 300))
      await worker.eval(() => vaultStops.goOn())
      await saving
      await ready(other)
      expect(await problems(other), step).toEqual([])
      await expect.poll(() => names(other, number)).toContain(step)
      // It stays in front: this page would read everything again when it is seen.
    }
    expect(await names(page, number)).toEqual(STEPS.toSorted())
  })

  it('changes nothing if a save fails, and saves once at the second try', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    const id = await add(page, number, 'first')
    await putDraft(page, number, 'bank')
    await (await vaultWorker(page)).eval(() => {
      const { put } = IDBObjectStore.prototype
      IDBObjectStore.prototype.put = function () {
        IDBObjectStore.prototype.put = put
        throw new DOMException('No space', 'QuotaExceededError')
      }
    })
    expect(await codeOf(saveForm(page, number, 'bank'))).toBe('NotSaved')
    expect(await names(page, number)).toEqual(['first'])
    // What was not saved does not come along with the next save.
    await page.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
    expect(await names(page, number)).toEqual([])
    await saveForm(page, number, 'bank')
    expect(await names(page, number)).toEqual(['bank'])
    expect(await names(await openApp(browser), number)).toEqual(['bank'])
  })

  it('says that the second copy could not be written, until it is', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await (await vaultWorker(page)).eval(() => {
      FileSystemFileHandle.prototype.createSyncAccessHandle = async () => {
        throw new DOMException('No space', 'QuotaExceededError')
      }
    })
    await add(page, number, 'saved')
    expect(await names(page, number)).toEqual(['saved'])
    expect(await problems(page)).toEqual([
      { type: 'secondCopy', number },
    ])
    expect(await problems(await openApp(browser))).toEqual([])
  })

  it('opens the database again if it was closed', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await add(page, number, 'first')
    await putDraft(page, number, 'second')
    await page.eval(() => new Promise((resolve) => {
      const request = indexedDB.open('y3p', 2)
      request.onupgradeneeded = () => request.transaction!.abort()
      request.onerror = resolve
    }))
    await saveForm(page, number, 'second')
    expect(await names(page, number)).toEqual(['first', 'second'])
  })

  it('goes on with all vaults after the core has stopped', async () => {
    const page = await openApp(browser)
    const other = await create(page, 'Other')
    const number = await create(page, 'Home')
    const id = await add(page, other, 'first')
    await putDraft(page, number, 'second')
    await (await vaultWorker(page)).eval(() => {
      // In the middle of the next call that looks at the clock
      const { now } = Date
      Date.now = () => {
        if (!new Error('Where from').stack!.includes('wasm'))
          return now()
        Date.now = now
        throw new Error('Invented')
      }
    })
    expect(await codeOf(saveForm(page, number, 'second'))).toBe('CoreStopped')
    expect(await page.eval((number, id) => vaults.run(number, 'code', id), other, id)).toMatchObject({
      code: expect.any(String),
    })
    await saveForm(page, number, 'second')
    expect(await names(page, number)).toEqual(['second'])
  })

  it('says so if its worker does not start, and never that there are no vaults', async () => {
    const page = await openApp(browser)
    const code = await codeOf(page.eval(async (password) => {
      globalThis.Worker = class {
        onerror = () => {}
        // Chrome says it once.
        postMessage = () => {
          setTimeout(this.onerror)
          this.onerror = () => {}
        }

        terminate = () => {}
      } as unknown as typeof Worker
      globalThis.vaults = modules.openVaults()
      await new Promise(resolve => setTimeout(resolve, 100))
      await vaults.create({
        name: 'Home',
        device: 'Laptop',
        password: modules.toUtf8(password),
      })
    }, PASSWORD))
    expect(code).toBe('Unknown')
    expect(await problems(page)).toEqual([
      { type: 'notStarted', code: 'Unknown' },
    ])
    expect(await page.eval(() => vaults.isReady.value)).toBe(false)
    expect(await codeOf(page.eval(() => vaults.move(1, 2, [])))).toBe('NotOpen')
  })

  describe('moving', () => {
    async function prepare(page: Page): Promise<{ from: number, to: number, ids: string[] }> {
      const from = await create(page, 'From')
      const to = await create(page, 'To')
      const ids = [await add(page, from, 'a'), await add(page, from, 'b')]
      await add(page, from, 'stays')
      return { from, to, ids }
    }
    const move = (page: Page, from: number, to: number, ids: string[]) =>
      page.eval((from, to, ids) => vaults.move(from, to, ids), from, to, ids)

    it('moves entries to another vault', async () => {
      const page = await openApp(browser)
      const { from, to, ids } = await prepare(page)
      const { moved, ...others } = await move(page, from, to, ids)
      expect(moved.toSorted()).toEqual(ids.toSorted())
      expect(others).toEqual({
        refused: [],
        damaged: [],
        conflicts: [],
        hasUnknown: false,
      })
      expect(await names(page, from)).toEqual(['stays'])
      expect(await names(page, from, { trash: true })).toEqual(['a', 'b'])
      expect(await names(page, to)).toEqual(['a', 'b'])

      expect(await codeOf(move(page, from, from, ids))).toBe('InvalidValue')
      await page.eval(number => vaults.lock(number), to)
      expect(await codeOf(move(page, from, to, ids))).toBe('NotOpen')
    })

    // The second one is only an earlier version: it was generated and copied, and then not used.
    it.each([
      { account: 'invented words' },
      {
        copied: ['invented words'],
      },
    ])('leaves entries where they were if another page saved something after they were copied: %o', async (changes) => {
      const page = await openApp(browser, { stops: true })
      const { from, to, ids } = await prepare(page)
      await putDraft(page, from, 'new')
      const answer = await page.eval(async number => vaults.run(number, 'saveForm', {
        draft: 'new',
        entry: null,
        kind: 'password',
        changes: { name: 'c', secret: 'in use' },
        start: null,
      }), from)
      const { id } = answer as { id: string }
      const other = await openApp(browser)
      const worker = await stopAt(page, 'after the transaction')
      const moving = move(page, from, to, [id, ids[0]!])
      await reached(worker, 'after the transaction')
      await putDraft(other, from, 'change')
      expect(await other.eval(async (number, entry, changes) => vaults.run(number, 'saveForm', {
        ...await vaults.run(number, 'startForm', entry),
        draft: 'change',
        changes,
      }), from, id, changes)).toEqual({ type: 'saved', id })
      expect(await other.eval((number, id) => vaults.run(number, 'secret', id, 'password'), from, id)).toEqual({ text: 'in use' })
      await worker.eval(() => vaultStops.goOn())
      expect(await moving).toEqual({
        moved: [],
        refused: [],
        damaged: [],
        conflicts: [],
        hasUnknown: false,
      })
      expect(await names(page, from)).toEqual(['a', 'b', 'c', 'stays'])
      expect(await names(page, to)).toEqual(['a', 'c'])
    })

    it('says that nothing was moved if only the copies could be saved', async () => {
      const page = await openApp(browser)
      const { from, to, ids } = await prepare(page)
      await (await vaultWorker(page)).eval(() => {
        const { put } = IDBObjectStore.prototype
        let saves = 0
        IDBObjectStore.prototype.put = function (...args) {
          if (this.name === 'vaults' && ++saves === 2)
            throw new DOMException('No space', 'QuotaExceededError')
          return put.apply(this, args)
        }
      })
      expect(await move(page, from, to, ids)).toEqual({
        moved: [],
        refused: [],
        damaged: [],
        conflicts: [],
        hasUnknown: false,
      })
      expect(await names(page, from)).toEqual(['a', 'b', 'stays'])
      expect(await names(page, to)).toEqual(['a', 'b'])
    })

    it('has each entry at least once if it ends at any step', async () => {
      const page = await openApp(browser, { stops: true })
      const another = await create(page, 'Another')
      const { from, to, ids } = await prepare(page)
      const worker = await stopAt(page)
      await move(page, from, to, ids)
      const steps = await worker.eval(() => vaultStops.steps())
      expect(steps.filter(step => step.startsWith('in the transaction'))).toHaveLength(2)
      for (const step of steps) {
        const id = await add(page, from, step)
        const worker = await stopAt(page, step)
        const moving = codeOf(move(page, from, to, [id]))
        await reached(worker, step)
        await page.eval(number => vaults.lock(number), another)
        expect(await moving, step).toBe('NotKnown')
        const all = [
          ...await names(page, from),
          ...await names(page, to),
        ].filter(name => name === step)
        expect([1, 2], step).toContain(all.length)
        expect(await unlock(page, another)).toEqual({ type: 'open' })
      }
      expect(await names(page, from)).toContain('stays')
    }, 120_000)
  })
})
