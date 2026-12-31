import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { changeSettings, closePages, codeOf, create, endIn, isLockedIn, isOpenIn, isUnlockedIn, kept, lock, moveClock, names, openApp, openPopup, putDraft, reached, rename, saveForm, stopAt, stopBackground, unlock, unlockFor, views } from './vault-help'

// When vaults lock, and that every page then has nothing of them any more. A page that Chrome has frozen
// answers only what needs no waiting.

const MINUTE = 60_000

describe('one browser', () => {
  let browser: Browser
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: 'current' })
  })
  afterEach(closePages)
  afterAll(() => browser?.close())

  /** As if this event had come from Chrome. */
  async function happens(event: 'idle' | 'beat', state = 'locked'): Promise<void> {
    const background = await browser.background()
    await background.eval((event, state) => {
      const { idle: { onStateChanged }, alarms: { onAlarm } } = chrome as any
      if (event === 'idle') {
        onStateChanged.dispatch(state)
      }
      else {
        onAlarm.dispatch({
          name: event,
          scheduledTime: Date.now(),
        })
      }
    }, event, state)
  }
  /** The last beat, as if the computer had been asleep since. Less than nothing: the clock went back. */
  const sleepFor = (page: Page, ms: number) => page.eval(ms => chrome.storage.session.set({ beat: Date.now() - ms }), ms)

  describe('the time', () => {
    it.each([5, 30, 60, 240, 1440] as const)('locks after %i minutes', async (minutes) => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      // Otherwise a clock that jumps looks like a computer that was asleep.
      await changeSettings(page, number, { lockWithComputer: false })
      await lock(page, number)
      const until = await unlockFor(page, number, minutes)
      expect(Math.abs(until - Date.now() - minutes * MINUTE)).toBeLessThan(10_000)

      const before = minutes * MINUTE - 20_000
      expect(await isOpenIn(await openApp(browser, { ahead: before }), number)).toBe(true)
      await moveClock(page, before)
      await rename(page, number, 'Still open')
      expect(await isOpenIn(await openApp(browser, { ahead: before + 25_000 }), number)).toBe(false)
      await moveClock(page, 25_000)
      // At the next use, whatever else has not run yet.
      expect(await codeOf(rename(page, number, 'No'))).toBe('NotOpen')
      expect(await isOpenIn(page, number)).toBe(false)
    })

    it('is kept by the background worker, also after Chrome has stopped it', async () => {
      const page = await openApp(browser)
      const other = await openApp(browser)
      const number = await create(page, 'Home')
      await isUnlockedIn(other, number)
      await endIn(page, number, 4000)
      // Its alarm is set when it has seen the change.
      await expect.poll(async () => (await page.eval(() => chrome.alarms.get('lock')))!.scheduledTime - Date.now()).toBeLessThan(4000)
      await stopBackground(browser)
      expect(await isOpenIn(page, number)).toBe(true)
      for (const each of [page, other])
        await expect.poll(() => isOpenIn(each, number), { timeout: 15_000 }).toBe(false)
      expect(await kept(page, number)).toEqual([])
      expect(await codeOf(rename(other, number, 'No'))).toBe('NotOpen')
    })

    it('is over for each vault alone, and the background worker rests when none is open', async () => {
      const page = await openApp(browser)
      const first = await create(page, 'First')
      const second = await create(page, 'Second')
      await endIn(page, first, 1500)
      await expect.poll(() => isOpenIn(page, first), { timeout: 10_000 }).toBe(false)
      expect(await isOpenIn(page, second)).toBe(true)
      const alarms = () => page.eval(async () => (await chrome.alarms.getAll()).map(({ name }) => name).sort())
      expect(await alarms()).toEqual(['beat', 'lock'])
      await lock(page, second)
      await expect.poll(alarms).toEqual([])
    })

    it('has a beat each minute, also if other vaults are opened in between', async () => {
      const page = await openApp(browser)
      const next = () => page.eval(async () => (await chrome.alarms.get('beat'))?.scheduledTime)
      await create(page, 'First')
      await expect.poll(next).toBeGreaterThan(Date.now())
      const before = await next()
      const second = await create(page, 'Second')
      await endIn(page, second, 20_000)
      // The plan has seen the change.
      await expect.poll(async () => (await page.eval(() => chrome.alarms.get('lock')))!.scheduledTime - Date.now()).toBeLessThan(20_000)
      expect(await next()).toBe(before)
    })

    it('ends after 5 minutes for a vault whose key could not be kept', async () => {
      const page = await openApp(browser)
      await page.eval(() => {
        const { storage: { session } } = chrome
        session.set = () => Promise.reject(new Error('No space'))
      })
      const number = await create(page, 'Home')
      expect(await kept(page, number)).toEqual([])
      await rename(page, number, 'Still open')
      // The page compares when another vault is open too.
      const other = await create(await openApp(browser), 'Other')
      await isUnlockedIn(page, other)
      expect(await isOpenIn(page, number)).toBe(true)
      await moveClock(page, 5 * MINUTE - 20_000)
      await rename(page, number, 'Again')
      await moveClock(page, 25_000)
      expect(await codeOf(rename(page, number, 'No'))).toBe('NotOpen')
    })
  })

  describe('several pages', () => {
    it('opens a vault that another page unlocks, and locks it in all of them', async () => {
      const page = await openApp(browser)
      const other = await openApp(browser)
      const number = await create(page, 'Home')
      await isUnlockedIn(other, number)
      await lock(other, number)
      await isLockedIn(page, number)
      await unlock(page, number)
      await isUnlockedIn(other, number)
      await rename(other, number, 'Both')
      await lock(page, number)
      await isLockedIn(other, number)
      expect(await kept(page, number)).toEqual([])
      expect(await isOpenIn(await openApp(browser), number)).toBe(false)
    })

    it.each([
      [
        'the channel',
        { isBlind: true },
      ],
      [
        'the storage',
        { isDeaf: true },
      ],
    ])('hears it by %s alone', async (_, options) => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      const other = await openApp(browser, options)
      expect(await isOpenIn(other, number)).toBe(true)
      await lock(page, number)
      await isLockedIn(other, number)
    })

    it.each(['locked', 'saved'] as const)('sees when it becomes visible what was %s, although nobody has announced it', async (what) => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      const other = await openApp(browser, { isBlind: true, isDeaf: true })
      const front = await openApp(browser)
      expect(await other.eval(() => document.visibilityState)).toBe('hidden')
      if (what === 'locked')
        await lock(page, number)
      else
        await rename(page, number, 'New name')
      expect((await views(other)).at(-1)).toMatchObject({ name: 'Home', open: true })
      await front.close()
      await other.send('Page.bringToFront')
      expect(await other.eval(() => document.visibilityState)).toBe('visible')
      await expect.poll(async () => (await views(other)).at(-1)).toMatchObject(what === 'locked'
        ? { name: null, open: false }
        : { name: 'New name', open: true })
    })

    it('locks in a frozen page before that wakes', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      const due = await create(page, 'Due')
      const other = await create(page, 'Other')
      const frozen = await openApp(browser)
      expect(await isOpenIn(frozen, number)).toBe(true)
      await endIn(page, due, 5000)
      // It has heard of that when it has heard of the next change.
      const later = await create(page, 'Later')
      await isUnlockedIn(frozen, later)
      await page.send('Page.bringToFront')
      const worker = await frozen.worker('vault')
      await browser.freeze(frozen)
      await lock(page, number)
      await isLockedIn(frozen, number)
      await expect.poll(() => frozen.workers('vault').includes(worker)).toBe(false)
      expect(await isOpenIn(frozen, due)).toBe(true)
      await expect.poll(() => isOpenIn(frozen, due), { timeout: 10_000 }).toBe(false)
      expect(await isOpenIn(frozen, other)).toBe(true)
      await frozen.send('Page.setWebLifecycleState', { state: 'active' })
      await rename(frozen, other, 'After waking')
      expect(await isOpenIn(page, due)).toBe(false)
    })

    it.each(['everyTime', 5] as const)('tells a frozen page that the time is shorter (%s)', async (lockAfter) => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      const frozen = await openApp(browser)
      expect(await isOpenIn(frozen, number)).toBe(true)
      await page.send('Page.bringToFront')
      await browser.freeze(frozen)
      await changeSettings(page, number, { lockAfter })
      if (lockAfter === 5) {
        expect(await isOpenIn(frozen, number)).toBe(true)
        await moveClock(frozen, 5 * MINUTE + 1000)
        await page.eval(() => new BroadcastChannel('y3p').postMessage({ check: true }))
      }
      await expect.poll(() => isOpenIn(frozen, number)).toBe(false)
      expect(await isOpenIn(page, number)).toBe(true)
    })

    it('reaches a page that has read the key just before it is removed', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      await page.eval(() => {
        const session = chrome.storage.session as unknown as Record<string, (names: unknown) => Promise<unknown>>
        const { remove } = session
        const gate = Promise.withResolvers<void>()
        globalThis.openGate = gate.resolve
        session.remove = async (names) => {
          await gate.promise
          await remove!.call(session, names)
        }
      })
      const locking = lock(page, number)
      const other = await openApp(browser, { isBlind: true })
      expect(await isOpenIn(other, number)).toBe(true)
      await page.eval(() => openGate())
      await locking
      await isLockedIn(other, number)
    })

    it('locks also if the popup closes right after the click', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      const popup = await openPopup(browser)
      await page.close()
      await popup.eval((number) => {
        void vaults.lock(number)
        window.close()
      }, number).catch(() => {})
      await popup.closed()
      const next = await openApp(browser)
      expect(await kept(next, number)).toEqual([])
      expect(await isOpenIn(next, number)).toBe(false)
    })

    describe('is locked by a page that is ended', () => {
      it.each([
        'before anything is removed',
        'after the key is removed',
        'after the names are read',
        'before it says so again',
      ] as const)('%s', async (when) => {
        const page = await openApp(browser)
        const number = await create(page, 'Home')
        const other = await openApp(browser)
        const frozen = await openApp(browser)
        const last = await openApp(browser)
        await browser.freeze(frozen)
        await page.eval((when) => {
          const session = chrome.storage.session as unknown as Record<string, (names: unknown) => Promise<unknown>>
          const never = () => new Promise(() => {})
          const { get, remove } = session
          if (when === 'before anything is removed') {
            session.remove = never
          }
          else if (when === 'after the key is removed') {
            session.get = never
          }
          else {
            session.get = async (names) => {
              const found = await get!.call(session, names)
              session.remove = async (names) => {
                if (when === 'before it says so again')
                  await remove!.call(session, names)
                await never()
              }
              return found
            }
          }
        }, when)
        void lock(page, number).catch(() => {})
        await new Promise(resolve => setTimeout(resolve, 100))
        await page.close()
        for (const each of [other, last, frozen])
          await isLockedIn(each, number)
        await expect.poll(() => kept(other, number)).toEqual([])
        expect(await isOpenIn(await openApp(browser), number)).toBe(false)
      })
    })
  })

  describe('"Every time"', () => {
    it('stays in its page, in the popup too, and the button Lock reaches all', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      await lock(page, number)
      await unlockFor(page, number, 'everyTime')
      const popup = await openPopup(browser)
      expect(await isOpenIn(popup, number)).toBe(false)
      const [name] = await kept(page, number)
      expect(name!.name).toMatch(/^own-/)
      await unlockFor(popup, number, 'everyTime')
      expect(await kept(page, number)).toHaveLength(2)
      expect(await isOpenIn(page, number)).toBe(true)

      await popup.close()
      await expect.poll(async () => (await kept(page, number)).length).toBe(1)
      expect(await isOpenIn(page, number)).toBe(true)
      const again = await openPopup(browser)
      expect(await isOpenIn(again, number)).toBe(false)
      await unlockFor(again, number, 'everyTime')
      await lock(again, number)
      await isLockedIn(page, number)
      expect(await kept(page, number)).toEqual([])
    })

    it.each(['everyTime', 30] as const)('ends in a frozen page 5 minutes after its own unlocking, and not in the popup (%s)', async (lockAfter) => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      await lock(page, number)
      const until = await unlockFor(page, number, 'everyTime')
      expect(Math.abs(until - Date.now() - 5 * MINUTE)).toBeLessThan(10_000)
      const [own] = await kept(page, number)
      await endIn(page, number, 8000, own!.name)
      const popup = await openPopup(browser)
      await browser.freeze(page)
      await unlockFor(popup, number, lockAfter)
      expect(await isOpenIn(page, number)).toBe(true)
      await expect.poll(() => isOpenIn(page, number), { timeout: 15_000 }).toBe(false)
      expect(Date.now()).toBeGreaterThan(until - 5 * MINUTE + 7000)
      expect(await isOpenIn(popup, number)).toBe(true)
      expect(await kept(popup, number)).toHaveLength(1)
    })

    it('locks when the page goes away, also if Chrome keeps it for the back button', async () => {
      const page = await openApp(browser)
      const watching = await openApp(browser)
      const number = await create(page, 'Home')
      await lock(page, number)
      await unlockFor(page, number, 'everyTime')
      await page.send('Page.navigate', {
        url: browser.url('popup.html'),
      })
      await expect.poll(() => kept(watching, number)).toEqual([])
    })
  })

  describe('two vaults are open and one is locked', () => {
    it.each(['everyTime', 30] as const)('leaves the other one open, with its form and a save (%s)', async (lockAfter) => {
      const page = await openApp(browser, { stops: true })
      const locked = await create(page, 'Locked')
      const number = await create(page, 'Home')
      await lock(page, number)
      await unlockFor(page, number, lockAfter)
      const other = await openApp(browser)
      await page.send('Page.bringToFront')
      // The page may wait a second for a save: once it is faster than that, and once not.
      for (const [name, wait] of [
        ['quick', 300],
        ['slow', null],
      ] as const) {
        await isUnlockedIn(page, locked)
        await putDraft(page, number, name)
        await putDraft(page, number, 'another form')
        const worker = await stopAt(page, 'after the transaction')
        const saving = saveForm(page, number, name)
        await reached(worker, 'after the transaction')
        await lock(other, locked)
        await isLockedIn(page, locked)
        if (wait) {
          await new Promise(resolve => setTimeout(resolve, wait))
          await worker.eval(() => vaultStops.goOn())
          // The answer itself came, and not only that it was saved.
          expect(await saving).toMatch(/^[0-9a-f]{32}$/)
        }
        else {
          expect(await saving).toBeNull()
        }
        expect(await isOpenIn(page, number)).toBe(true)
        expect(await isOpenIn(page, locked)).toBe(false)
        expect((await names(page, number)).filter(each => each === name)).toEqual([name])
        await saveForm(page, number, 'another form')
        await unlock(other, locked)
      }
      expect(await names(page, number)).toEqual([
        'another form',
        'another form',
        'quick',
        'slow',
      ])
      expect(await isOpenIn(other, number)).toBe(lockAfter !== 'everyTime')
    })

    it('saves what it was saving in the locked one, and never shows that again', async () => {
      const page = await openApp(browser, { stops: true })
      const number = await create(page, 'Home')
      await putDraft(page, number, 'last')
      const worker = await stopAt(page, 'after the transaction')
      const saving = saveForm(page, number, 'last')
      await reached(worker, 'after the transaction')
      await page.eval((number) => {
        globalThis.shown = 0
        void vaults.lock(number)
        const look = () => {
          shown += Number(vaults.views.value.some(view => view.number === number && view.open))
          setTimeout(look)
        }
        look()
      }, number)
      expect(await codeOf(page.eval(number => vaults.run(number, 'code', ''), number))).toBe('NotOpen')
      await worker.eval(() => vaultStops.goOn())
      expect(await saving).toMatch(/^[0-9a-f]{32}$/)
      await expect.poll(() => page.workers('vault').includes(worker)).toBe(false)
      expect(await page.eval(() => shown)).toBe(0)
      await unlock(page, number)
      expect(await names(page, number)).toEqual(['last'])
    })

    it.each([
      'by another page',
      'by the background worker, when its time is over',
      'at the next use, when its time is over',
    ] as const)('saves the draft of a form when it is locked %s', async (how) => {
      const page = await openApp(browser)
      const other = await openApp(browser)
      const number = await create(page, 'Home')
      await isUnlockedIn(other, number)
      await changeSettings(page, number, { lockWithComputer: false })
      await page.send('Page.bringToFront')
      // Any change will do for the draft.
      await page.eval(() => {
        globalThis.asked = []
        vaults.beforeLock((number) => {
          asked.push(number)
          return vaults.run(number, 'renameVault', 'Draft')
        })
      })
      const [worker] = page.workers('vault')
      if (how === 'by another page') {
        await lock(other, number)
      }
      else if (how === 'at the next use, when its time is over') {
        await moveClock(page, 31 * MINUTE)
        expect(await codeOf(page.eval(number => vaults.run(number, 'code', ''), number))).toBe('NotOpen')
      }
      else {
        await endIn(other, number, 2000)
      }
      await expect.poll(() => isOpenIn(page, number), { timeout: 10_000 }).toBe(false)
      await expect.poll(() => page.workers('vault').includes(worker!)).toBe(false)
      expect(await page.eval(() => asked)).toEqual([number])
      await lock(other, number)
      await unlock(other, number)
      expect((await views(other)).find(view => view.number === number)).toMatchObject({ name: 'Draft', open: true })
    })

    it('waits for the draft of a form for 300 milliseconds at most, and not at all in a hidden page', async () => {
      const page = await openApp(browser)
      const other = await openApp(browser)
      const number = await create(page, 'Home')
      await isUnlockedIn(other, number)
      await page.send('Page.bringToFront')
      const locksAfter = async (each: Page, ms: number | null) => {
        await each.eval((ms) => {
          globalThis.asked = []
          vaults.beforeLock((number) => {
            asked.push(number)
            return new Promise(resolve => ms !== null && setTimeout(resolve, ms))
          })
        }, ms)
        const [worker] = each.workers('vault')
        const start = Date.now()
        await lock(each, number)
        // It is gone from the screen at once.
        expect(await isOpenIn(each, number)).toBe(false)
        await expect.poll(() => each.workers('vault').includes(worker!), { interval: 10 }).toBe(false)
        const time = Date.now() - start
        const given = await each.eval(() => asked)
        await unlock(each, number)
        await isUnlockedIn(page, number)
        await isUnlockedIn(other, number)
        return { time, given }
      }
      const slow = await locksAfter(page, null)
      expect(slow.given).toEqual([number])
      expect(slow.time).toBeGreaterThanOrEqual(290)
      expect(slow.time).toBeLessThan(900)
      const quick = await locksAfter(page, 20)
      expect(quick.time).toBeLessThan(290)
      const hidden = await locksAfter(other, null)
      expect(hidden.given).toEqual([])
      expect(hidden.time).toBeLessThan(290)
    })
  })

  describe('while a password is being checked', () => {
    it.each(['the screen', 'another page'] as const)('is not opened if %s locks it', async (what) => {
      const page = await openApp(browser)
      const other = await openApp(browser)
      const number = await create(page, 'Home')
      await lock(page, number)
      await browser.background()
      const unlocking = codeOf(unlock(page, number))
      await expect.poll(() => page.workers('vault').length, { interval: 5 }).toBe(2)
      if (what === 'the screen')
        await happens('idle')
      else
        await lock(other, number)
      expect(await unlocking).toBe('NotOpen')
      expect(await kept(page, number)).toEqual([])
      for (const each of [page, other])
        expect(await isOpenIn(each, number)).toBe(false)
      // The password was right, and works again.
      expect(await unlock(page, number)).toEqual({ type: 'open' })
    })

    it('opens it if only another vault is locked', async () => {
      const page = await openApp(browser)
      const other = await openApp(browser)
      const number = await create(page, 'Home')
      const locked = await create(page, 'Other')
      await isUnlockedIn(other, locked)
      await lock(page, number)
      const unlocking = codeOf(unlock(page, number))
      await expect.poll(() => page.workers('vault').length, { interval: 5 }).toBe(2)
      await lock(other, locked)
      expect(await unlocking).toEqual({ type: 'open' })
    })

    it('leaves a new vault locked if the screen locks before it is there', async () => {
      const page = await openApp(browser)
      await browser.background()
      const creating = create(page, 'New')
      await expect.poll(() => page.workers('vault').length, { interval: 5 }).toBe(2)
      await happens('idle')
      const number = await creating
      expect(await kept(page, number)).toEqual([])
      expect((await views(page)).find(view => view.number === number)).toMatchObject({ open: false })
      expect(await unlock(page, number)).toEqual({ type: 'open' })
    })
  })

  it('wipes every copy of a key that a page reads and does not use', async () => {
    const page = await openApp(browser)
    const number = await create(page, 'Home')
    await page.eval(() => {
      const session = chrome.storage.session as any
      const { get } = session
      globalThis.copies = []
      session.get = async (names: unknown) => {
        const found = await get.call(session, names)
        for (const { key } of Object.values<any>(found)) {
          if (key)
            copies.push(new Uint8Array(key))
        }
        return found
      }
    })
    const left = () => page.eval(() => [
      copies.length,
      copies.filter(copy => copy.some(byte => byte !== 0)).length,
    ])
    // The page compares, and has the vault already.
    await endIn(await openApp(browser), number, 10 * MINUTE)
    await expect.poll(left).toEqual([1, 0])
    await lock(page, number)
    const [read, unwiped] = await left()
    expect(read).toBeGreaterThanOrEqual(1)
    expect(unwiped).toBe(0)
  })

  describe('with the computer', () => {
    async function prepare(): Promise<{ page: Page, stays: number, locks: number, own: number }> {
      const page = await openApp(browser)
      const stays = await create(page, 'Stays')
      const locks = await create(page, 'Locks')
      const own = await create(page, 'Own')
      await changeSettings(page, stays, { lockWithComputer: false })
      await lock(page, own)
      await unlockFor(page, own, 'everyTime')
      return { page, stays, locks, own }
    }
    const open = async (page: Page) => (await views(page)).filter(({ open }) => open).map(({ name }) => name)

    it('honors a computer lock opt-out while a settings read is stalled on another page', async () => {
      const page = await openApp(browser)
      const stays = await create(page, 'Stays')
      const locks = await create(page, 'Locks')
      const other = await openApp(browser)
      await other.eval((number) => {
        const local = chrome.storage.local
        const get = local.get.bind(local)
        Object.defineProperty(local, 'get', {
          value: (key: string) => String(key) === `settings-${number}`
            ? new Promise(() => {})
            : get(key),
        })
      }, stays)
      await changeSettings(page, stays, { lockWithComputer: false })
      await happens('idle')
      await isLockedIn(other, locks)
      expect(await open(other)).toEqual(['Stays'])
      expect(await kept(page, stays)).toMatchObject([
        { name: `open-${stays}` },
      ])
    })

    it('locks when the screen locks, except for a vault that shall not', async () => {
      const { page } = await prepare()
      await browser.freeze(page)
      await happens('idle')
      await expect.poll(() => open(page)).toEqual(['Stays'])
    })

    it('stays open while nobody uses the computer', async () => {
      const { page } = await prepare()
      await happens('idle', 'idle')
      await happens('idle', 'active')
      // A lock would come at once.
      await new Promise(resolve => setTimeout(resolve, 500))
      expect(await open(page)).toEqual(['Stays', 'Locks', 'Own'])
    })

    it('takes the key of a closed page also if the settings cannot be read', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      const bare = await browser.page('test.html')
      await page.close()
      const background = await browser.background()
      await background.eval((name) => {
        const { local } = chrome.storage
        const get = local.get.bind(local) as (names: unknown) => Promise<object>
        Object.assign(globalThis, {
          repair: () => Object.defineProperty(local, 'get', { value: get }),
        })
        Object.defineProperty(local, 'get', {
          configurable: true,
          writable: true,
          value: async (names: unknown) => {
            if (String(names) === name)
              throw new Error('Invented')
            return await get(names)
          },
        })
      }, `settings-${number}`)
      try {
        expect(await kept(bare, number)).toHaveLength(1)
        await happens('idle')
        await expect.poll(() => kept(bare, number)).toEqual([])
      }
      finally {
        await background.eval(() => void (globalThis as any).repair())
        await bare.close()
      }
    })

    it('locks when the clock went back', async () => {
      const { page } = await prepare()
      await sleepFor(page, -4 * MINUTE)
      await happens('beat')
      await expect.poll(() => open(page)).toEqual(['Stays'])
    })

    it.each(['unlocked', 'made'] as const)('locks after a sleep also if a vault is %s before anything else', async (what) => {
      const { page } = await prepare()
      const late = await create(page, 'Late')
      await lock(page, late)
      await sleepFor(page, 4 * MINUTE)
      // Both write a new beat.
      if (what === 'unlocked')
        await unlock(page, late)
      else
        await create(page, 'New')
      expect(await open(page)).toEqual([
        'Stays',
        what === 'unlocked'
          ? 'Late'
          : 'New',
      ])
    })

    it('locks after a sleep also if a shorter time is chosen before anything else', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      await sleepFor(page, 4 * MINUTE)
      expect(await codeOf(changeSettings(page, number, { lockAfter: 5 }))).toBe('NotOpen')
      expect(await open(page)).toEqual([])
    })

    it('locks when the beat was missing for more than 3 minutes', async () => {
      const { page } = await prepare()
      await sleepFor(page, 2.5 * MINUTE)
      await happens('beat')
      await expect.poll(() => page.eval(async () => {
        const { beat } = await chrome.storage.session.get<{ beat: number }>('beat')
        return Math.abs(Date.now() - beat) < 10_000
      })).toBe(true)
      expect(await open(page)).toEqual(['Stays', 'Locks', 'Own'])
      await sleepFor(page, 3.1 * MINUTE)
      await happens('beat')
      await expect.poll(() => open(page)).toEqual(['Stays'])
    })

    it('looks at the beat itself in a page that is opened, or that becomes visible', async () => {
      const { page } = await prepare()
      const other = await openApp(browser)
      await sleepFor(page, 4 * MINUTE)
      expect(await open(await openApp(browser))).toEqual(['Stays'])
      await expect.poll(() => open(page)).toEqual(['Stays'])

      await unlock(page, (await views(page)).at(-1)!.number)
      await expect.poll(() => open(other)).toEqual(['Stays', 'Own'])
      await sleepFor(page, 4 * MINUTE)
      await page.send('Page.bringToFront')
      await expect.poll(() => open(page)).toEqual(['Stays'])
    })
  })
})

declare global {
  // eslint-disable-next-line vars-on-top
  var asked: number[]
  // eslint-disable-next-line vars-on-top
  var copies: Uint8Array[]
  // eslint-disable-next-line vars-on-top
  var openGate: () => void
  // eslint-disable-next-line vars-on-top
  var shown: number
}
