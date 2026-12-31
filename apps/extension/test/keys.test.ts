import type { Browser, Context, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { profileFolder, start } from './store-help'
import { add, changePassword, codeOf, create, isLockedIn, isOpenIn, lock, names, openApp, PASSWORD, problems, reached, STEPS, stopAt, testWorker, unlock, vaultWorker, views } from './vault-help'

// New keys, erasing and removing: what is left on this device afterwards, also after a crash.

const NEXT = 'the next invented words'

let browser: Browser | undefined
afterEach(async () => {
  await browser?.close()
  browser = undefined
})
const launched = async () => browser = await launch({ extension: 'test', chrome: 'current' })

function opening(worker: Context, number: number, typed: { password: string } | { kit: string }) {
  return worker.eval((number, typed) => workerModules.keys.opening(number, typed), number, typed)
}
function secrets(worker: Context, number: number, password = PASSWORD) {
  return worker.eval((number, password) => workerModules.keys.secrets(number, password), number, password)
}

function newKit(page: Page, number: number, kind: 'normal' | 'strict' = 'normal') {
  return page.eval(async (number, kind, password) => {
    const { kit, deleted } = await vaults.run(number, 'newKit', {
      password: modules.toUtf8(password),
    }, kind)
    return {
      id: kit.id,
      code: kit.code,
      squares: kit.drawing.dark.length,
      size: kit.drawing.size,
      isDrawn: kit.drawing.dark.includes(1),
      deleted,
    }
  }, number, kind, PASSWORD)
}

/** A worker that was started after `stopNew`, once it stands still there. The one with the open vaults runs beside it. */
async function workerAt(page: Page, step: string): Promise<Context> {
  return await vi.waitFor(async () => {
    for (const worker of page.workers('vault')) {
      if (await worker.eval(step => location.hash !== '' && vaultStops.steps().at(-1) === step, step))
        return worker
    }
    throw new Error(`Not at ${step}`)
  }, 10_000)
}

/** One of the two files of every second copy cannot be written by this worker, until `repairFiles`. */
function breakFile(worker: Context) {
  return worker.eval(() => {
    const { createSyncAccessHandle } = FileSystemFileHandle.prototype
    FileSystemFileHandle.prototype.createSyncAccessHandle = function () {
      if (this.name.endsWith('.a'))
        throw new DOMException('No space', 'QuotaExceededError')
      return createSyncAccessHandle.call(this)
    }
    Object.assign(globalThis, {
      repairFiles: () => Object.assign(FileSystemFileHandle.prototype, { createSyncAccessHandle }),
    })
  })
}

/** Saves a password, as a form does. */
async function setPassword(page: Page, number: number, entry: string | null, secret: string, name = 'Bank'): Promise<string> {
  return await page.eval(async (number, entry, secret, name) => {
    const draft = crypto.randomUUID()
    const start = entry && (await vaults.run(number, 'startForm', entry)).start
    const form = {
      draft,
      entry,
      kind: 'password',
      changes: { name, secret },
      start,
    } as const
    await vaults.run(number, 'putDraft', form)
    const answer = await vaults.run(number, 'saveForm', form)
    if (answer?.type !== 'saved')
      throw new Error(answer?.type)
    return answer.id
  }, number, entry, secret, name)
}
/** An unsaved form for a saved entry. */
function leaveDraft(page: Page, number: number, entry: string, id: string, changes: { secret?: string, name?: string }) {
  return page.eval(async (number, entry, draft, changes) => {
    const { start } = await vaults.run(number, 'startForm', entry)
    await vaults.run(number, 'putDraft', {
      draft,
      entry,
      kind: 'password',
      changes,
      start,
    })
    return start
  }, number, entry, id, changes)
}
async function draftsOf(page: Page, number: number) {
  return (await page.eval(number => vaults.run(number, 'listDrafts'), number)).map(({ id }) => id).sort()
}

/** The ids of the earlier copies that can be read, in the order of the saves. */
async function copiesOf(page: Page, number: number) {
  return (await page.eval(number => vaults.run(number, 'earlierCopies'), number)).filter(({ readable }) => readable).map(({ id }) => id).sort()
}

const remove = (page: Page, number: number) => page.eval(number => vaults.removeVault(number), number)

describe('new keys', () => {
  it.each(['password', 'kit'] as const)('nothing opens with the old %s, and the kit can be confirmed', async (what) => {
    const page = await openApp(await launched())
    const number = await create(page, 'Home')
    const old = await newKit(page, number)
    expect(old).toMatchObject({ squares: old.size ** 2, isDrawn: true, deleted: 0 })
    for (const name of ['first', 'second', 'third'])
      await add(page, number, name)
    const worker = await testWorker(page)
    const before = what === 'password'
      ? { password: PASSWORD }
      : { kit: old.code }
    const { opens, all } = await opening(worker, number, before)
    expect(opens).toBe(all)
    expect(all).toBeGreaterThan(4)
    const earlier = await copiesOf(page, number)
    let after: typeof before = { password: NEXT }
    if (what === 'password') {
      expect(await changePassword(page, number, NEXT)).toBe(0)
    }
    else {
      const { id, code, deleted } = await newKit(page, number)
      expect(deleted).toBe(0)
      after = { kit: code }
      expect((await opening(worker, number, before)).opens).toBeGreaterThan(0)
      expect(await codeOf(page.eval((number, id) => vaults.run(number, 'confirmKit', id), number, old.id))).toBe('Changed')
      await page.eval((number, id) => vaults.run(number, 'confirmKit', id), number, id)
      expect((await views(page))[0]!.backup).toEqual({ state: 'none', kitSaved: true })
    }
    expect((await opening(worker, number, before)).opens).toBe(0)
    const now = await opening(worker, number, after)
    expect(now.opens).toBe(now.all)
    // As after any save: the oldest, the last one, and what was replaced now.
    expect(earlier).toHaveLength(3)
    expect(await copiesOf(page, number)).toEqual([
      earlier[0],
      earlier[2],
      expect.any(String),
    ])
    expect(await problems(page)).toEqual([])
  })

  it.each(['password', 'kit'] as const)('after a kill at any step of a new %s, all opens with one of them', async (what) => {
    for (const step of STEPS) {
      const profile = profileFolder()
      const first = await start('SQLite', { profile })
      const page = await openApp(first, { stops: true })
      const number = await create(page, 'Home')
      const { code } = await newKit(page, number)
      await add(page, number, 'first')
      const worker = await stopAt(page, step)
      const saving = (what === 'password'
        ? changePassword(page, number, NEXT)
        : newKit(page, number)).catch(() => {})
      await reached(worker, step)
      await first.kill()
      await saving

      const again = await start('SQLite', { profile })
      const after = await openApp(again)
      const reader = await testWorker(after)
      const old = what === 'password'
        ? { password: PASSWORD }
        : { kit: code }
      const { opens, all } = await opening(reader, number, old)
      const index = STEPS.indexOf(step)
      // Not saved, or saved: then the opening of the page has written the files again.
      if (what === 'password') {
        expect([0, all], step).toContain(opens)
        if (step !== 'in the transaction')
          expect(opens === 0, step).toBe(index >= STEPS.indexOf('after the transaction'))
        expect(await unlock(after, number, opens
          ? PASSWORD
          : NEXT), step).toEqual({ type: 'open' })
      }
      else {
        // Nobody has seen the new one, so the old one has to work, and more than once.
        const withKit = () => after.eval((number, code) => vaults.unlock(number, {
          kit: modules.toUtf8(code),
        }, 30), number, code)
        expect(await withKit(), step).toEqual({ type: 'newPassword' })
        await after.eval((number, password) => vaults.resetPassword(number, modules.toUtf8(password)), number, NEXT)
        await lock(after, number)
        expect(await withKit(), step).toEqual({ type: 'newPassword' })
        await after.eval(number => vaults.lock(number), number)
        expect(await unlock(after, number, NEXT), step).toEqual({ type: 'open' })
      }
      expect(await names(after, number), step).toEqual(['first'])
      expect(await problems(after), step).toEqual([])
      await again.close()
    }
  }, 240_000)

  it('leaves the old password working if the disk is full in the middle', async () => {
    const page = await openApp(await launched(), { stops: true })
    const number = await create(page, 'Home')
    await add(page, number, 'first')
    const worker = await stopAt(page, 'before the transaction')
    const changing = codeOf(changePassword(page, number, NEXT))
    await reached(worker, 'before the transaction')
    // What Chrome says then
    await worker.eval(() => {
      navigator.storage.estimate = async () => ({ usage: 1000, quota: 1000 })
      vaultStops.goOn()
    })
    expect(await changing).toBe('DiskFull')
    const { opens, all } = await opening(await testWorker(page), number, { password: PASSWORD })
    expect(opens).toBe(all)
    await lock(page, number)
    const next = await openApp(browser!)
    expect(await unlock(next, number)).toEqual({ type: 'open' })
    expect(await names(next, number)).toEqual(['first'])
  })

  it('gives no kit to a page whose vault was locked meanwhile', async () => {
    const page = await openApp(await launched())
    const number = await create(page, 'Home')
    expect(await codeOf(page.eval(async (number, password) => {
      const making = vaults.run(number, 'newKit', {
        password: modules.toUtf8(password),
      }, 'normal')
      await vaults.lock(number)
      return await making
    }, number, PASSWORD))).toBe('NotKnown')
    await unlock(page, number)
    expect((await views(page))[0]!.backup).toMatchObject({ state: 'none', kitSaved: false })
  })

  it('gives no kit that was saved before its vault was locked, and wipes it', async () => {
    const page = await openApp(await launched(), { stops: true })
    const number = await create(page, 'Home')
    const worker = await stopAt(page, 'a file written')
    await page.eval((number, password) => {
      // The page gets the same bytes as this.
      const { postMessage } = Worker.prototype
      Worker.prototype.postMessage = function (this: Worker, ...args: [any]) {
        Worker.prototype.postMessage = postMessage
        this.addEventListener('message', ({ data }) => {
          if (data.result?.kit)
            Object.assign(globalThis, { given: data.result.kit.drawing.dark })
        })
        postMessage.apply(this, args)
      }
      Object.assign(globalThis, {
        making: vaults.run(number, 'newKit', {
          password: modules.toUtf8(password),
        }, 'normal').then(() => 'given', ({ code }) => code),
      })
    }, number, PASSWORD)
    await reached(worker, 'a file written')
    // A visible page lets its worker finish this.
    const locking = lock(page, number)
    await isLockedIn(page, number)
    await worker.eval(() => vaultStops.goOn())
    await locking
    expect(await page.eval(() => (globalThis as any).making)).toBe('NotKnown')
    expect(await page.eval(() => {
      const { given } = globalThis as any
      return {
        size: given.length > 0,
        isWiped: given.every((dark: number) => dark === 0),
      }
    })).toEqual({ size: true, isWiped: true })
    expect(await unlock(page, number)).toEqual({ type: 'open' })
    expect((await views(page))[0]!.backup).toEqual({ state: 'none', kitSaved: false })
  })

  it('does not know of a new kit whose worker ended before it answered', async () => {
    const page = await openApp(await launched(), { stops: true })
    const locked = await create(page, 'Locked')
    const number = await create(page, 'Home')
    const old = await newKit(page, number)
    await page.eval((number, id) => vaults.run(number, 'confirmKit', id), number, old.id)
    await add(page, number, 'first')
    const worker = await stopAt(page, 'after the transaction')
    const making = codeOf(newKit(page, number))
    await reached(worker, 'after the transaction')
    await lock(page, locked)
    expect(await making).toBe('NotKnown')
    expect((await views(page))[1]!.backup).toEqual({ state: 'none', kitSaved: false })
    await lock(page, number)
    expect(await unlock(page, number)).toEqual({ type: 'open' })
    expect(await names(page, number)).toEqual(['first'])
  })

  it('gives nothing that is saved to a form whose vault was locked meanwhile', async () => {
    const page = await openApp(await launched())
    const number = await create(page, 'Home')
    const id = await setPassword(page, number, null, 'first secret')
    const start = await page.eval(async (number, id) => (await vaults.run(number, 'startForm', id)).start, number, id)
    await setPassword(page, number, id, 'second secret')
    expect(await codeOf(page.eval(async (number, entry, start) => {
      const form = {
        draft: crypto.randomUUID(),
        entry,
        kind: 'password',
        changes: { secret: 'mine' },
        start,
      } as const
      await vaults.run(number, 'putDraft', form)
      const saving = vaults.run(number, 'saveForm', form)
      await vaults.lock(number)
      return await saving
    }, number, id, start))).toMatch(/^(NotOpen|NotKnown)$/)
  })

  it('does not open a new vault if the computer locks while it is made', async () => {
    const page = await openApp(await launched())
    expect(await page.eval(async (password) => {
      const { session } = chrome.storage
      const get = session.get.bind(session)
      Object.defineProperty(session, 'get', {
        configurable: true,
        async value(key: string) {
          if (key === 'beat') {
            Object.defineProperty(session, 'get', { value: get })
            new BroadcastChannel('y3p').postMessage({ computer: 'locked' })
            await new Promise(resolve => setTimeout(resolve, 200))
          }
          return await get(key)
        },
      })
      const number = await vaults.create({
        name: 'Home',
        device: 'This device',
        password: modules.toUtf8(password),
      }).catch(() => null)
      return {
        number,
        open: vaults.views.value.some(({ open }) => open),
        kept: await get('open-1'),
      }
    }, PASSWORD)).toMatchObject({ open: false, kept: {} })
  })

  it('nothing opens with the old password after the database went back and the second copy was taken', async () => {
    const page = await openApp(await launched())
    const number = await create(page, 'Home')
    await add(page, number, 'first')
    const worker = await testWorker(page)
    await worker.eval(() => workerModules.backups.remember())
    await changePassword(page, number, NEXT)
    await lock(page, number)
    await worker.eval(() => workerModules.backups.damage('copyNewer'))
    const next = await openApp(browser!)
    const { choice } = await next.eval(() => vaults.storeProblem(1))
    expect(await next.eval((choice, password) => vaults.takeSecondCopy(choice, {
      password: modules.toUtf8(password),
    }), choice, NEXT)).toMatchObject({ type: 'open' })
    expect((await opening(worker, number, { password: PASSWORD })).opens).toBe(0)
    const { opens, all } = await opening(worker, number, { password: NEXT })
    expect(opens).toBe(all)
  })
})

describe('erasing', () => {
  async function prepare(page: Page) {
    const number = await create(page, 'Home')
    const id = await setPassword(page, number, null, 'erased-1')
    await setPassword(page, number, id, 'erased-2')
    const other = await setPassword(page, number, null, 'stays', 'Shop')
    return { number, id, other }
  }

  it.each([true, false])('erases entries with their drafts, and earlier copies: %s', async (alsoCopies) => {
    const page = await openApp(await launched())
    const { number, id, other } = await prepare(page)
    await leaveDraft(page, number, id, 'of-erased', { secret: 'typed' })
    await leaveDraft(page, number, other, 'of-other', { secret: 'typed too' })
    const erase = (ids: string[]) => codeOf(page.eval((number, ids, alsoCopies) => vaults.run(number, 'eraseEntries', ids, alsoCopies), number, ids, alsoCopies))
    // It is not in the trash.
    expect(await erase([id])).toBe('Changed')
    await page.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
    expect(await erase([id, other])).toBe('Changed')
    expect(await names(page, number, { trash: true })).toEqual(['Bank'])
    expect(await erase([id])).toEqual({ drafts: 1 })
    expect(await erase([id])).toEqual({ drafts: 0 })
    expect(await draftsOf(page, number)).toEqual(['of-other'])
    expect(await names(page, number)).toEqual(['Shop'])
    const left = await secrets(await testWorker(page), number)
    expect(left).toContain('stays')
    expect(left).toContain('typed too')
    expect(left.includes('erased-')).toBe(!alsoCopies)
  })

  it.each(['eraseEntries', 'clearVersions'] as const)('says after %s that a second copy still has the secret, until it is written', async (name) => {
    const page = await openApp(await launched())
    const { number, id } = await prepare(page)
    if (name === 'eraseEntries')
      await page.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
    else
      await setPassword(page, number, id, 'in-use')
    const vault = await vaultWorker(page)
    await breakFile(vault)
    // Read in the same moment as the answer, as a screen does.
    expect(await page.eval(async (number, name, id) => {
      await (name === 'eraseEntries'
        ? vaults.run(number, name, [id], true)
        : vaults.run(number, name, id, 'password', true))
      return vaults.problems.value
    }, number, name, id)).toEqual([
      { type: 'oldCopy', number },
    ])
    const worker = await testWorker(page)
    expect(await secrets(worker, number)).toContain('erased-')
    await vault.eval(() => void (globalThis as any).repairFiles())
    await page.eval(number => vaults.rewriteOldCopy(number), number)
    expect(await problems(page)).toEqual([])
    expect(await secrets(worker, number)).not.toContain('erased-')
  })

  it('leaves what was typed in an open form, without the erased secret', async () => {
    const page = await openApp(await launched())
    const { number, id } = await prepare(page)
    const start = await leaveDraft(page, number, id, 'open', { secret: 'typed' })
    await page.eval(() => new Promise<void>((resolve) => {
      void navigator.locks.request('draft-open', () => {
        resolve()
        return new Promise(() => {})
      })
    }))
    await page.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
    expect(await page.eval((number, id) => vaults.run(number, 'eraseEntries', [id], true), number, id)).toEqual({ drafts: 0 })
    // It keeps its draft again, and then it is saved.
    const form = {
      draft: 'open',
      entry: id,
      kind: 'password',
      changes: { secret: 'typed' },
      start,
    } as const
    await page.eval((number, form) => vaults.run(number, 'putDraft', form), number, form)
    const left = await secrets(await testWorker(page), number)
    expect(left).toContain('typed')
    expect(left).not.toContain('erased-')
    expect(await page.eval((number, form) => vaults.run(number, 'saveForm', form), number, form)).toEqual({ type: 'entryGone', where: 'erased' })
  })

  it('clears versions, and keeps what was typed since', async () => {
    const page = await openApp(await launched())
    const { number, id } = await prepare(page)
    // It began when the first of them was in use.
    await leaveDraft(page, number, id, 'old', { secret: 'typed' })
    await setPassword(page, number, id, 'in-use')
    await page.eval((number, id) => vaults.run(number, 'clearVersions', id, 'password', true), number, id)
    const left = await secrets(await testWorker(page), number)
    expect(left).toContain('in-use')
    expect(left).toContain('typed')
    expect(left).not.toContain('erased-')
    expect(await page.eval(number => vaults.run(number, 'openDraft', 'old'), number)).toMatchObject({
      changes: { secret: 'typed' },
    })
  })

  it.each([
    'goes on',
    'is closed',
    'still saves while the vault locks',
  ])('stays erased while another page keeps a draft, if the page that erases then %s', async (then) => {
    const other = await openApp(await launched())
    // As in a second window. Coming to the front would make it read the vault again.
    await other.eval(() => {
      addEventListener('visibilitychange', event => event.stopImmediatePropagation(), true)
      Object.defineProperty(document, 'visibilityState', { value: 'visible' })
    })
    const page = await openApp(browser!, { stops: true })
    const { number, id } = await prepare(page)
    await expect.poll(() => names(other, number)).toEqual(['Bank', 'Shop'])
    const start = await leaveDraft(other, number, id, 'open', { secret: 'typed' })
    const formOf = (secret: string) => ({
      draft: 'open',
      entry: id,
      kind: 'password' as const,
      changes: { secret },
      start,
    })
    await page.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
    await expect.poll(() => names(other, number, { trash: true })).toEqual(['Bank'])

    const worker = await stopAt(page, 'after the transaction')
    const erasing = page.eval((number, id) => vaults.run(number, 'eraseEntries', [id], true), number, id).catch(() => {})
    await reached(worker, 'after the transaction')
    if (then === 'is closed')
      await page.close()
    // The other page has heard nothing of it.
    expect(await names(other, number, { trash: true })).toEqual(['Bank'])
    if (then === 'still saves while the vault locks') {
      await other.eval((number, form) => {
        vaults.beforeLock(() => vaults.run(number, 'putDraft', form))
        return vaults.lock(number)
      }, number, formOf('typed more'))
      // Until its worker has ended. That of the page that erases ends too, after a second.
      await new Promise(resolve => setTimeout(resolve, 500))
    }
    else {
      expect(await codeOf(other.eval((number, form) => vaults.run(number, 'putDraft', form), number, formOf('typed more')))).toEqual(expect.any(String))
    }
    if (then === 'goes on')
      await worker.eval(() => vaultStops.goOn())
    await erasing
    await other.close()

    const next = await openApp(browser!)
    if (!await isOpenIn(next, number))
      await unlock(next, number)
    expect(await names(next, number)).toEqual(['Shop'])
    expect(await draftsOf(next, number)).toEqual(['open'])
    const left = await secrets(await testWorker(next), number)
    expect(left).toContain('typed more')
    expect(left).not.toContain('erased-')
  })

  it('warns in another page too that a second copy still has the secret, if that kept a draft meanwhile', async () => {
    const other = await openApp(await launched())
    const page = await openApp(browser!, { stops: true })
    const { number, id } = await prepare(page)
    await expect.poll(() => names(other, number)).toEqual(['Bank', 'Shop'])
    const start = await leaveDraft(other, number, id, 'open', { secret: 'typed' })
    await page.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
    await expect.poll(() => names(other, number, { trash: true })).toEqual(['Bank'])
    for (const one of [page, other])
      await breakFile(await vaultWorker(one))

    const worker = await stopAt(page, 'after the transaction')
    const erasing = page.eval((number, id) => vaults.run(number, 'eraseEntries', [id], true), number, id)
    await reached(worker, 'after the transaction')
    expect(await codeOf(other.eval((number, entry, start) => vaults.run(number, 'putDraft', {
      draft: 'open',
      entry,
      kind: 'password',
      changes: { secret: 'typed more' },
      start,
    }), number, id, start))).toEqual(expect.any(String))
    await worker.eval(() => vaultStops.goOn())
    await erasing
    expect(await problems(page)).toContainEqual({ type: 'oldCopy', number })
    await expect.poll(() => problems(other)).toContainEqual({ type: 'oldCopy', number })
  })

  it('keeps a draft without reading the vault again while another page saves something else', async () => {
    const other = await openApp(await launched())
    const page = await openApp(browser!, { stops: true })
    const { number, id } = await prepare(page)
    await expect.poll(() => names(other, number)).toEqual(['Bank', 'Shop'])
    const start = await leaveDraft(other, number, id, 'open', { secret: 'typed' })
    const worker = await stopAt(page, 'after the transaction')
    const adding = add(page, number, 'third')
    await reached(worker, 'after the transaction')
    expect(await codeOf(other.eval((number, entry, start) => vaults.run(number, 'putDraft', {
      draft: 'open',
      entry,
      kind: 'password',
      changes: { secret: 'typed more' },
      start,
    }), number, id, start))).toEqual(expect.any(String))
    // It would know the new entry by now.
    expect(await names(other, number)).toEqual(['Bank', 'Shop'])
    await worker.eval(() => vaultStops.goOn())
    await adding
  })

  it('has all of it or nothing after a kill at any step', async () => {
    for (const step of STEPS) {
      const profile = profileFolder()
      const first = await start('SQLite', { profile })
      const page = await openApp(first, { stops: true })
      const { number, id } = await prepare(page)
      await leaveDraft(page, number, id, 'of-erased', { secret: 'typed' })
      await page.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
      const worker = await stopAt(page, step)
      const erasing = page.eval((number, id) => vaults.run(number, 'eraseEntries', [id], true), number, id).catch(() => {})
      await reached(worker, step)
      await first.kill()
      await erasing

      const again = await start('SQLite', { profile })
      const after = await openApp(again)
      const left = await secrets(await testWorker(after), number)
      expect(left, step).toContain('stays')
      expect(left.includes('typed'), step).toBe(left.includes('erased-'))
      if (step !== 'in the transaction')
        expect(left.includes('erased-'), step).toBe(STEPS.indexOf(step) < STEPS.indexOf('after the transaction'))
      await again.close()
    }
  }, 240_000)
})

describe('removing', () => {
  const putBack = (page: Page, number: number) => page.eval(async number => (await vaults.putBack(number)).type, number)
  const deleteForGood = (page: Page, number: number) => page.eval(number => vaults.deleteForGood(number), number)
  const removed = (page: Page) => page.eval(async () => (await vaults.removedVaults()).map(({ number }) => number))
  /** Everything with this number, in all places. */
  async function left(page: Page, number: number) {
    const worker = await testWorker(page)
    const { row, files, copies, drafts } = await worker.eval(number => workerModules.store.everything(number), number)
    const numbers = await worker.eval(() => workerModules.store.numbers())
    const values = await page.eval(async number => Object.keys({
      ...await chrome.storage.local.get(null),
      ...await chrome.storage.session.get(null),
    }).filter(name => new RegExp(`^(mark|settings|tries|open|own)-${number}(-|$)`).test(name)), number)
    return {
      row,
      files: files.filter(Boolean),
      copies,
      drafts,
      values,
      isListed: numbers.includes(number),
    }
  }
  const NOTHING = {
    row: null,
    files: [],
    copies: [],
    drafts: [],
    values: [],
    isListed: false,
  }

  /** From the commit under the lock to the end of `Store.erase`. */
  const DELETING = [
    'under the lock',
    'after comparing',
    'under the lock, 2',
    'a file erased',
    'a file erased, 2',
    'before the transaction',
    'in the transaction',
    'after the transaction',
  ]

  /** A removed vault with an earlier copy, a draft and settings, and one that stays. */
  async function prepare(page: Page): Promise<number> {
    const number = await create(page, 'Home')
    await add(page, number, 'first')
    const id = await setPassword(page, number, null, 'invented')
    await leaveDraft(page, number, id, 'unsaved', { secret: 'typed' })
    await page.eval(number => vaults.changeSettings(number, { showName: true }), number)
    await remove(page, number)
    return number
  }

  it('locks a vault everywhere, and puts it back with its drafts', async () => {
    const page = await openApp(await launched())
    const other = await openApp(browser!)
    const number = await prepare(page)
    expect(await isOpenIn(page, number)).toBe(false)
    await expect.poll(async () => (await views(other))[0]).toMatchObject({ open: false, removed: true })
    expect(await other.eval(() => vaults.removedVaults())).toEqual([
      {
        number,
        name: 'Home',
        removedAt: expect.any(Number),
        changedAt: expect.any(Number),
        lastBackup: null,
        inUse: false,
        oldKept: false,
      },
    ])
    expect(await other.eval(number => vaults.datesOf(number), number)).toEqual({
      changedAt: expect.any(Number),
      lastBackup: null,
    })
    expect(await putBack(other, number)).toBe('back')
    expect(await removed(page)).toEqual([])
    expect(await codeOf(deleteForGood(page, number))).toBe('Changed')
    expect(await unlock(page, number)).toEqual({ type: 'open' })
    expect(await names(page, number)).toEqual(['Bank', 'first'])
    expect(await draftsOf(page, number)).toEqual(['unsaved'])
  })

  it('removes a vault that was never unlocked here, and keeps the last draft of an open form', async () => {
    const page = await openApp(await launched())
    const number = await create(page, 'Home')
    await page.eval((number) => {
      vaults.beforeLock(() => vaults.run(number, 'putDraft', {
        draft: 'last',
        entry: null,
        kind: 'password',
        changes: { secret: 'typed' },
        start: null,
      }))
    }, number)
    await remove(page, number)
    expect(await putBack(page, number)).toBe('back')
    await lock(page, number)
    const next = await openApp(browser!)
    await remove(next, number)
    expect(await removed(next)).toEqual([number])
    await putBack(next, number)
    await unlock(next, number)
    expect(await draftsOf(next, number)).toEqual(['last'])
  })

  it('compares instead of putting back a vault that is in use again', async () => {
    const page = await openApp(await launched())
    const number = await create(page, 'Home')
    await add(page, number, 'first')
    await remove(page, number)
    const worker = await testWorker(page)
    const twin = await worker.eval(number => workerModules.keys.twin(number), number)
    const next = await openApp(browser!)
    expect(await next.eval(() => vaults.removedVaults())).toMatchObject([
      { number, inUse: true },
    ])
    await unlock(next, twin)
    expect(await next.eval(async (number) => {
      const answer = await vaults.putBack(number)
      if (answer.type !== 'inUse')
        throw new Error(answer.type)
      return [answer.number, (await vaults.openBackup(answer.file)).type]
    }, number)).toEqual([twin, 'compare'])
    expect(await removed(next)).toEqual([number])
  })

  it('deletes everything, tells the other pages, and never uses the number again', async () => {
    const page = await openApp(await launched())
    const other = await openApp(browser!)
    const number = await prepare(page)
    // As if it had synced there: only a person can allow a host.
    await page.eval(() => {
      const origins = ['https://storage.example/*']
      chrome.permissions.getAll = (async () => ({
        origins: [...origins],
      })) as typeof chrome.permissions.getAll
      chrome.permissions.remove = (async () => origins.pop()) as unknown as typeof chrome.permissions.remove
    })
    await deleteForGood(page, number)
    expect(await left(page, number)).toEqual(NOTHING)
    await expect.poll(() => page.eval(() => chrome.permissions.getAll())).toEqual({ origins: [] })
    await expect.poll(() => views(other)).toEqual([])
    expect(await codeOf(putBack(other, number))).toBe('NoVault')
    expect(await create(page, 'Next')).toBe(number + 1)
    expect((await views(page)).map(view => view.number)).toEqual([number + 1])
  })

  it('is deleted to the end after a kill at any step, once the user began', async () => {
    for (const step of DELETING) {
      const profile = profileFolder()
      const first = await start('SQLite', { profile })
      const page = await openApp(first, { stops: true })
      const number = await prepare(page)
      await page.eval(step => modules.stopNew(step), step)
      const deleting = deleteForGood(page, number).catch(() => {})
      await workerAt(page, step)
      await first.kill()
      await deleting

      const again = await start('SQLite', { profile })
      const after = await openApp(again)
      if (DELETING.indexOf(step) < 2) {
        // Nothing was written yet. It is still a removed vault.
        expect(await removed(after), step).toEqual([number])
        await deleteForGood(after, number)
      }
      else {
        expect(await views(after), step).toEqual([])
        expect(await removed(after), step).toEqual([])
      }
      await expect.poll(() => left(after, number), { message: step, timeout: 10_000 }).toEqual(NOTHING)
      expect(await create(after, 'Next'), step).toBe(number + 1)
      await again.close()
    }
  }, 240_000)

  it('is deleted whole while a second page puts it back or saves a draft at any step', async () => {
    const browser = await launched()
    for (const step of DELETING) {
      const page = await openApp(browser, { stops: true })
      const number = await prepare(page)
      const other = await openApp(browser)
      await page.eval(step => modules.stopNew(step), step)
      const deleting = deleteForGood(page, number)
      const worker = await workerAt(page, step)
      const puttingBack = codeOf(putBack(other, number))
      const reader = await testWorker(other)
      const draft = await reader.eval(number => workerModules.store.putDraft('late', number), number)
      // The other one waits for the lock then.
      await new Promise(resolve => setTimeout(resolve, 200))
      await worker.eval(() => vaultStops.goOn())
      await deleting
      expect(draft, step).toBe('NoVault')
      expect(await puttingBack, step).toBe('NoVault')
      expect(await left(other, number), step).toEqual(NOTHING)
      expect((await views(other)).some(view => view.number === number), step).toBe(false)
      await page.close()
      await other.close()
    }
  }, 240_000)
})

describe('a new vault with new keys', () => {
  const copy = (page: Page, from: number, password: string, withTrash: boolean) => page.eval((from, password, withTrash) => vaults.copyToNewVault(from, {
    name: 'New',
    device: 'Laptop',
    password: modules.toUtf8(password),
    withTrash,
  }), from, password, withTrash)

  it('has all entries, refuses the old password, and leaves the old vault as it is', async () => {
    const page = await openApp(await launched())
    const from = await create(page, 'Old')
    const id = await setPassword(page, from, null, 'invented')
    await add(page, from, 'thrown away')
    await page.eval(async (from) => {
      const entry = vaults.entries(from).value.find(({ name }) => name === 'thrown away')!
      await vaults.run(from, 'trash', [entry.id])
    }, from)
    expect(await codeOf(copy(page, from, PASSWORD, true))).toBe('OldPassword')
    expect(await views(page)).toHaveLength(1)
    const without = await copy(page, from, NEXT, false)
    expect(without).toEqual({
      number: from + 1,
      copied: 1,
      refused: [],
      conflicts: [],
      hasUnknown: false,
      mark: expect.anything(),
    })
    const { number, copied } = await copy(page, from, NEXT, true)
    expect(copied).toBe(2)
    expect(await names(page, number)).toEqual(['Bank'])
    expect(await names(page, number, { trash: true })).toEqual(['thrown away'])
    expect(await names(page, from)).toEqual(['Bank'])
    expect(await page.eval((from, id) => vaults.run(from, 'secret', id, 'password'), from, id)).toEqual({ text: 'invented' })
    await lock(page, number)
    expect(await unlock(page, number, NEXT)).toEqual({ type: 'open' })
    await remove(page, from)
    expect(await names(page, number)).toEqual(['Bank'])
  })

  it('remembers which secrets were changed since, and what the old vault got', async () => {
    const page = await openApp(await launched())
    const from = await create(page, 'Old')
    const bank = await setPassword(page, from, null, 'invented')
    const shop = await setPassword(page, from, null, 'another', 'Shop')
    const { number, mark } = await page.eval(async (from, password) => {
      const { number, mark } = await vaults.copyToNewVault(from, {
        name: 'New',
        device: 'Laptop',
        password: modules.toUtf8(password),
        withTrash: false,
      })
      return {
        number,
        mark: mark!.toBase64(),
      }
    }, from, NEXT)
    const fresh = () => page.eval(number => vaults.fresh(number).value && {
      ...vaults.fresh(number).value,
      mark: null,
    }, number)
    expect(await fresh()).toEqual({
      from,
      storage: null,
      mark: null,
      ids: expect.arrayContaining([bank, shop]),
      done: [],
      refused: 0,
      hasUnknown: false,
    })
    // Only a new name
    await setPassword(page, number, bank, 'invented', 'My bank')
    expect(await fresh()).toMatchObject({ done: [] })
    await setPassword(page, number, bank, 'changed there')
    await expect.poll(fresh).toMatchObject({
      done: [bank],
    })
    await page.eval((number, shop) => vaults.run(number, 'tickFresh', [shop, 'ff'], true), number, shop)
    await expect.poll(fresh).toMatchObject({
      done: [bank, shop],
    })
    await page.eval((number, bank) => vaults.run(number, 'tickFresh', [bank], false), number, bank)
    await lock(page, number)
    await unlock(page, number, NEXT)
    expect(await fresh()).toMatchObject({
      done: [shop],
    })

    const since = () => page.eval(async (from, mark) => {
      const { entries } = await vaults.run(from, 'changedSince', Uint8Array.fromBase64(mark))
      return entries.map(({ name }) => name)
    }, from, mark)
    expect(await since()).toEqual([])
    await setPassword(page, from, null, 'too late', 'Later')
    expect(await since()).toEqual(['Later'])

    await page.eval(number => vaults.run(number, 'endFresh'), number)
    await expect.poll(fresh).toBe(null)
  })

  it('locks the new vault as the old one', async () => {
    const page = await openApp(await launched())
    const from = await create(page, 'Old')
    await page.eval(from => vaults.changeSettings(from, { lockAfter: 'everyTime', lockWithComputer: false, showName: true }), from)
    const { number } = await copy(page, from, NEXT, false)
    expect(await page.eval(number => modules.readSettings(number), number)).toMatchObject({
      lockAfter: 'everyTime',
      lockWithComputer: false,
      showName: false,
    })
    // No key for the other pages
    expect(await page.eval(number => chrome.storage.session.get(`open-${number}`), number)).toEqual({})
  })

  it.each(['this page', 'another page'])('does not open the new vault if %s locks the old one meanwhile', async (who) => {
    const page = await openApp(await launched(), { stops: true })
    const from = await create(page, 'Old')
    await add(page, from, 'first')
    const other = await openApp(browser!)
    await page.eval(() => modules.stopNew('after the transaction'))
    const copying = copy(page, from, NEXT, false)
    const worker = await workerAt(page, 'after the transaction')
    await lock(who === 'this page'
      ? page
      : other, from)
    await isLockedIn(page, from)
    await worker.eval(() => vaultStops.goOn())
    const { number, copied } = await copying
    expect(copied).toBe(1)
    expect(await views(page)).toMatchObject([
      { number: from, open: false },
      { number, open: false },
    ])
    expect(await unlock(page, number, NEXT)).toEqual({ type: 'open' })
    expect(await names(page, number)).toEqual(['first'])
  })

  it('copies nothing out of a vault that the sleep of the computer locks', async () => {
    const page = await openApp(await launched())
    const number = await create(page, 'Home')
    expect(await codeOf(page.eval(async (number, password) => {
      await chrome.storage.session.set({ beat: Date.now() - 3_600_000 })
      return await vaults.copyToNewVault(number, {
        name: 'New',
        device: 'This device',
        password: modules.toUtf8(password),
        withTrash: false,
      })
    }, number, NEXT))).toBe('NotOpen')
    expect(await views(page)).toMatchObject([
      { number, open: false },
    ])
  })

  it('opens a backup as a separate vault', async () => {
    const page = await openApp(await launched())
    const from = await create(page, 'Old')
    await newKit(page, from)
    await add(page, from, 'first')
    const open = (password: string) => page.eval(async (from, password) => {
      const { file } = await vaults.run(from, 'startExport', vaults.kit(from).value!.id)
      return await vaults.copyToNewVault(from, {
        name: 'Separate',
        device: 'Laptop',
        password: modules.toUtf8(password),
        withTrash: false,
      }, new Blob([file]))
    }, from, password)
    expect(await codeOf(open(PASSWORD))).toBe('OldPassword')
    const { number, copied } = await open(NEXT)
    expect(copied).toBe(1)
    expect(await names(page, number)).toEqual(['first'])
    expect(await page.eval(number => vaults.kit(number).value, number)).toBe(null)
  })
})
