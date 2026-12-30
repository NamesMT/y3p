import type { Page } from '@local/browser-tests'
import { builds } from '@local/browser-tests'
import { describe, expect, it } from 'vitest'
import { breakDatabase, profileFolder, start } from './store-help'
import { add, codeOf, create, names, openApp, PASSWORD, problems, SETUP_KEY, testWorker, unlock, views } from './vault-help'

// What a page has of the vaults while Chrome's database does not open, and what it offers of a vault that has only
// earlier copies left.

const NEW_PASSWORD = 'other invented words'

/** A real vault with a normal kit and one code, and its backup. */
async function withKit(page: Page): Promise<{ code: string, file: string }> {
  const worker = await testWorker(page)
  const { number, code } = await worker.eval(password => workerModules.store.createWithKit('normal', password), PASSWORD)
  await unlock(page, number)
  await add(page, number, 'first')
  const file = await page.eval(async (number) => {
    const exported = await vaults.run(number, 'startExport', vaults.kit(number).value!.id)
    const text = exported.file.toBase64()
    await vaults.run(number, 'finishExport', exported)
    return text
  }, number)
  return { code, file }
}

function draftsOf(page: Page, number: number) {
  return page.eval(async number =>
    (await vaults.run(number, 'listDrafts')).map(({ name, opens }) => ({ name, opens })), number)
}
function typeForm(page: Page, number: number, name: string) {
  return page.eval((number, name, secret) => vaults.run(number, 'putDraft', {
    draft: name,
    entry: null,
    kind: 'code',
    changes: { name, secret },
    start: null,
  }), number, name, SETUP_KEY)
}

/** Opens the file like a backup of vault 1. Gives what came of it. */
function restore(page: Page, file: string, kit: string) {
  return page.eval(async (file, kit, password) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(kit),
    }, 1)
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    return await preview.restore('Phone', modules.toUtf8(password))
  }, file, kit, NEW_PASSWORD)
}

describe.each(['SQLite', 'LevelDB'] as const)('with %s', (kind) => {
  const STOPPED = { type: 'noDatabase', canReplace: false }
  const STILL_STOPPED = { type: 'noDatabase', canReplace: true }
  const copiesOf = (page: Page) => page.eval(async () => (await vaults.run(1, 'earlierCopies')).map(({ id }) => id))
  const replace = (page: Page) => page.eval(() => vaults.replaceDatabase())

  /** A vault with a code, an unsaved form and earlier copies, whose database does not open any more. */
  async function prepare(more?: (page: Page) => Promise<unknown>) {
    const profile = profileFolder()
    const browser = await start(kind, { profile })
    const page = await openApp(browser)
    await create(page, 'Home')
    const id = await add(page, 1, 'first')
    await typeForm(page, 1, 'generated')
    const copies = await copiesOf(page)
    expect(copies).not.toEqual([])
    await more?.(page)
    await browser.close()
    return {
      profile,
      id,
      copies,
      putBack: breakDatabase(kind, profile),
    }
  }

  /** Starts Chrome once with a database that does not open, and closes it again. */
  async function failOnce(profile: string): Promise<void> {
    const browser = await start(kind, { profile })
    expect(await problems(await openApp(browser))).toContainEqual(STOPPED)
    await browser.close()
  }

  it('only shows the second copies until Chrome was started again, and then has everything', async () => {
    const { profile, id, copies, putBack } = await prepare()
    const second = await start(kind, { profile })
    const page = await openApp(second)
    const other = await openApp(second)
    for (const one of [page, other]) {
      expect(await problems(one)).toEqual([STOPPED])
      expect(await views(one)).toMatchObject([
        { number: 1, open: false, readOnly: true },
      ])
    }
    expect(await unlock(page, 1)).toEqual({ type: 'open' })
    await expect.poll(() => views(other)).toMatchObject([
      { name: 'Home', open: true, readOnly: true },
    ])
    expect(await page.eval(id => vaults.run(1, 'code', id), id)).toMatchObject({
      code: expect.stringMatching(/^\d{6}$/),
    })
    for (const changing of [
      () => page.eval(() => vaults.run(1, 'renameVault', 'No')),
      () => typeForm(page, 1, 'No'),
      () => create(page, 'No'),
      () => page.eval(() => vaults.removeVault(1)),
    ])
      expect(await codeOf<unknown>(changing())).toBe('NoDatabase')
    // The database fails for the first time, so there is no other way than a new start.
    expect(await codeOf(replace(page))).toBe('CannotOpen')
    expect(await problems(page)).toEqual([STOPPED])
    await second.close()
    putBack()

    const again = await openApp(await start(kind, { profile }))
    expect(await problems(again)).toEqual([])
    await unlock(again, 1)
    expect(await names(again, 1)).toEqual(['first'])
    expect(await draftsOf(again, 1)).toEqual([
      { name: 'generated', opens: true },
    ])
    expect(await copiesOf(again)).toEqual(copies)
    await add(again, 1, 'second')
  })

  it('makes a new database when it fails again, with the vault as in its second copy, for all pages', async () => {
    const { profile } = await prepare()
    await failOnce(profile)
    const browser = await start(kind, { profile })
    const page = await openApp(browser)
    const other = await openApp(browser)
    expect(await problems(page)).toEqual([STILL_STOPPED])
    expect(await problems(other)).toEqual([STILL_STOPPED])
    expect(await unlock(other, 1)).toEqual({ type: 'open' })
    await Promise.all([
      replace(page),
      replace(other),
    ])
    for (const one of [page, other]) {
      await expect.poll(() => problems(one)).toEqual([])
      await expect.poll(() => views(one)).toMatchObject([
        { name: 'Home', open: true, readOnly: false },
      ])
      expect(await names(one, 1)).toEqual(['first'])
    }
    expect(await draftsOf(page, 1)).toEqual([])
    expect(await copiesOf(page)).toEqual([])
    await add(page, 1, 'second')
    await expect.poll(() => names(other, 1)).toEqual(['first', 'second'])
    await browser.close()

    const again = await openApp(await start(kind, { profile }))
    expect(await problems(again)).toEqual([])
    await unlock(again, 1)
    expect(await names(again, 1)).toEqual(['first', 'second'])
  })

  it('says of each vault what a new database lacks, and makes none if the user could not know', async () => {
    const { profile } = await prepare(async (page) => {
      await create(page, 'Without a copy')
      await page.eval(async () => {
        const folder = await navigator.storage.getDirectory()
        for (const file of ['vault-2.a', 'vault-2.b'])
          await folder.removeEntry(file).catch(() => {})
      })
    })
    await failOnce(profile)
    const browser = await start(kind, { profile })
    const page = await openApp(browser)
    expect(await problems(page)).toEqual([
      STILL_STOPPED,
      { type: 'notShown', number: 2 },
    ])
    // The mark knows of a save that this page has not heard of.
    await page.eval(async () => {
      const { 'mark-1': mark } = await chrome.storage.local.get<Record<string, { count: number }>>('mark-1')
      await chrome.storage.local.set({
        'mark-1': { ...mark, count: mark!.count + 1 },
      })
    })
    expect(await codeOf(replace(page))).toBe('Changed')
    expect(await problems(page)).toEqual([
      STILL_STOPPED,
      { type: 'lacksLast', number: 1 },
      { type: 'notShown', number: 2 },
    ])
    await replace(page)
    expect(await problems(page)).toEqual([
      { type: 'verdict', number: 1, verdict: 'olderThanMark' },
      { type: 'verdict', number: 2, verdict: 'missing' },
    ])
  })

  it('offers no new database after an update of y3p in the same Chrome', async () => {
    const { profile } = await prepare()
    const browser = await start(kind, { profile })
    expect(await problems(await openApp(browser))).toEqual([STOPPED])
    // For Chrome, the same as an update
    await browser.load(builds.test!)
    await new Promise(resolve => setTimeout(resolve, 1000))
    expect(await problems(await openApp(browser))).toEqual([STOPPED])
  })

  it('lets a page go on whose database is open, while another page cannot open it', async () => {
    const browser = await start(kind)
    const page = await openApp(browser)
    await create(page, 'Home')
    await add(page, 1, 'first')
    await page.eval(() => chrome.storage.session.set({ stopped: 'restart' }))
    const other = await openApp(browser)
    expect(await problems(other)).toEqual([STOPPED])
    await add(page, 1, 'second')
    expect(await problems(page)).toEqual([])
    // It sees what is saved, because each save has a second copy.
    await expect.poll(() => names(other, 1)).toEqual(['first', 'second'])
    expect(await codeOf(other.eval(() => vaults.run(1, 'renameVault', 'No')))).toBe('NoDatabase')
  })

  it('changes nothing in a database of a newer version, and says so', async () => {
    const browser = await start(kind)
    const page = await openApp(browser)
    await create(page, 'Home')
    await add(page, 1, 'first')
    await page.eval(() => new Promise<void>((resolve) => {
      const request = indexedDB.open('y3p', 2)
      request.onsuccess = () => {
        request.result.close()
        resolve()
      }
    }))
    const before = await page.eval(() => chrome.storage.local.get(null))
    const old = await openApp(browser, { waits: false })
    await expect.poll(() => problems(old), { timeout: 10_000 }).toEqual([
      { type: 'notStarted', code: 'NewerDatabase' },
    ])
    expect(await codeOf(create(old, 'No'))).toBe('NewerDatabase')
    expect(await old.eval(() => chrome.storage.local.get(null))).toEqual(before)
    expect(await old.eval(async () => await indexedDB.databases())).toEqual([
      { name: 'y3p', version: 2 },
    ])
  })
})

it('opens the newest earlier copy of a missing vault with its kit, and keeps the others', async () => {
  const browser = await start('SQLite')
  const page = await openApp(browser)
  const { code } = await withKit(page)
  await add(page, 1, 'second')
  await add(page, 1, 'third')
  await typeForm(page, 1, 'generated')
  await page.eval(() => vaults.lock(1))
  const count = (await (await testWorker(page)).eval(() => workerModules.store.befores(1))).length
  await (await testWorker(page)).eval(() => workerModules.backups.onlyEarlier())

  const next = await openApp(browser)
  expect(await next.eval(() => vaults.storeProblem(1))).toMatchObject({
    state: 'missing',
    copy: null,
    earlier: expect.any(Number),
    isDamaged: false,
  })
  const file = await next.eval(async () => new Uint8Array(await (await vaults.earlierCopy(1))!.file.arrayBuffer()).toBase64())
  expect(await codeOf(restore(next, file, code.replace(/.$/, last => last === '2'
    ? '3'
    : '2')))).toBe('TypingMistake')
  expect(await restore(next, file, code)).toEqual({
    number: 1,
    deleted: 0,
    hasOther: false,
    oldCopyLeft: false,
    notRemoved: [],
  })
  expect(await names(next, 1)).toEqual(['first', 'second'])
  expect(await draftsOf(next, 1)).toEqual([
    { name: 'generated', opens: true },
  ])
  const copies = await next.eval(async () => await Promise.all((await vaults.run(1, 'earlierCopies')).map(async ({ id }) => (await vaults.run(1, 'compare', id)).differences.length)))
  expect(copies).toHaveLength(count)
  expect(await problems(next)).toEqual([])
})
