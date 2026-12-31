import type { Browser, Page } from '@local/browser-tests'
import type { KitKind } from '@y3p/core'
import { launch } from '@local/browser-tests'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterEach, expect, it } from 'vitest'
import { forge } from '../../../packages/core/src/testing'
import { add, changePassword, changeSettings, closePages, codeOf, create, lock, moveClock, names, openApp, PASSWORD, reached, rename, stopAt, testWorker, unlock, vaultWorker, views } from './vault-help'

const start = () => launch({ extension: 'test', chrome: 'current' })
let browser: Browser
afterEach(async () => {
  await closePages()
  await browser?.close()
})

async function withKit(page: Page, kind: KitKind) {
  const worker = await testWorker(page)
  const { number, code } = await worker.eval((kind, password) => workerModules.store.createWithKit(kind, password), kind, PASSWORD)
  expect(await unlock(page, number)).toEqual({ type: 'open' })
  const id = await page.eval(number => vaults.kit(number).value!.id, number)
  await worker.eval((id, number) => workerModules.store.confirmKit(id, number), id, number)
  return { number, code, id }
}

async function picker(page: Page, number: number, during?: 'edit' | 'password' | 'wrong') {
  return await page.eval(async (number, during) => {
    const folder = await navigator.storage.getDirectory()
    const handle = await folder.getFileHandle('backup', { create: true })
    let suggested = ''
    window.showSaveFilePicker = async ({ suggestedName }) => {
      suggested = suggestedName
      return {
        name: handle.name,
        createWritable: () => handle.createWritable(),
        async getFile() {
          if (during === 'wrong') {
            const bytes = new Uint8Array(await (await handle.getFile()).arrayBuffer())
            bytes[bytes.length - 1]! ^= 1
            return new File([bytes], 'backup')
          }
          if (during === 'password') {
            await vaults.run(number, 'changePassword', {
              password: modules.toUtf8('invented words for a test'),
            }, modules.toUtf8('another password'))
          }
          if (during === 'edit') {
            const form = {
              draft: 'second',
              kind: 'password',
              entry: null,
              changes: { name: 'second', secret: 'invented' },
              start: null,
            } as const
            await vaults.run(number, 'putDraft', form)
            if ((await vaults.run(number, 'saveForm', form))?.type !== 'saved')
              throw new Error('The second entry was not saved')
          }
          return await handle.getFile()
        },
      } as FileSystemFileHandle
    }
    const promise = modules.exportBackup(vaults, number)
    if (!suggested)
      throw new Error('Missed the click')
    const result = await promise
    return {
      suggested,
      result,
      file: new Uint8Array(await (await handle.getFile()).arrayBuffer()).toBase64(),
    }
  }, number, during)
}

it.each(['normal', 'strict'] as const)('restores all codes with a %s kit in a new profile', async (kind) => {
  browser = await start()
  const page = await openApp(browser)
  const { number, code, id } = await withKit(page, kind)
  const ids = await page.eval(async number => await Promise.all(['first', 'second'].map(async (name, index) => {
    const form = {
      draft: name,
      entry: null,
      kind: 'code',
      changes: {
        name,
        secret: index ? 'JBSWY3DPEHPK3PXP' : 'A4DQOBYHA4DQOBYH',
      },
      start: null,
    } as const
    await vaults.run(number, 'putDraft', form)
    const answer = await vaults.run(number, 'saveForm', form)
    if (answer?.type !== 'saved')
      throw new Error('Missing code')
    return answer.id
  })), number)
  const codes = async (page: Page, number: number) => {
    await (await vaultWorker(page)).eval(() => {
      Date.now = () => 1_800_000_001_000
    })
    return await page.eval((number, ids) => Promise.all(ids.map(id => vaults.run(number, 'code', id))), number, ids)
  }
  const { suggested, result, file } = await picker(page, number)
  expect(suggested).toMatch(/^y3p-\d{4}-\d\d-\d\d-\d{4}-....\.y3p$/)
  expect(suggested.endsWith(`-${id}.y3p`)).toBe(true)
  expect(result).toEqual({ state: 'saved', file: 'backup' })
  expect((await views(page))[0]!.backup.state).toBe('fine')
  const before = await codes(page, number)
  expect(before[0]).not.toEqual(before[1])
  await closePages()
  await browser.close()

  browser = await start()
  const other = await openApp(browser)
  const { number: restored } = await other.eval(async (file, code, kind, password) => {
    const result = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
      password: kind === 'strict'
        ? modules.toUtf8(password)
        : undefined,
    })
    if (result.type !== 'restore')
      throw new Error(result.type)
    return await result.restore('Phone', result.needsPassword
      ? modules.toUtf8('fresh password')
      : undefined)
  }, file, code, kind, PASSWORD)
  expect((await views(other))[0]!.backup).toEqual({ state: 'none', kitSaved: true })
  expect(await names(other, restored)).toEqual(['first', 'second'])
  await lock(other, restored)
  if (kind === 'normal')
    expect(await unlock(other, restored)).toMatchObject({ type: 'wrong' })
  expect(await unlock(other, restored, kind === 'normal'
    ? 'fresh password'
    : PASSWORD)).toEqual({ type: 'open' })
  expect(await codes(other, restored)).toEqual(before)
})

it('never confirms the wrong bytes, a later edit or a changed strict password', async () => {
  browser = await start()
  const page = await openApp(browser)
  const { number } = await withKit(page, 'strict')
  await add(page, number, 'first')
  expect(await codeOf(picker(page, number, 'wrong'))).toBe('ReadBack')
  expect((await views(page))[0]!.backup.state).toBe('none')
  await picker(page, number, 'edit')
  expect((await views(page))[0]!.backup).toMatchObject({ state: 'behind', entries: 1 })
  // It may have been the file of the last export that is damaged now.
  expect(await codeOf(picker(page, number, 'wrong'))).toBe('ReadBack')
  expect((await views(page))[0]!.backup.state).toBe('unknown')
  await picker(page, number, 'password')
  expect((await views(page))[0]!.backup).toEqual({ state: 'none', kitSaved: true })
})

it('refuses to forget a healthy vault', async () => {
  browser = await start()
  const page = await openApp(browser)
  const number = await create(page, 'Home')
  expect(await codeOf(page.eval(number => vaults.forget(number), number))).toBe('Changed')
})

it('brings nothing back if another page saved something after the comparison', async () => {
  browser = await start()
  const page = await openApp(browser)
  const other = await openApp(browser)
  await create(page, 'Home')
  const worker = await testWorker(page)
  const { file } = await worker.eval(password => workerModules.backups.branching(password), PASSWORD)
  // It was made beside the page.
  await lock(page, 1)
  await unlock(page, 1)
  const before = await names(page, 1)
  const result = await page.eval(file => vaults.openBackup(new Blob([
    Uint8Array.fromBase64(file),
  ])), file)
  if (result.type !== 'compare')
    throw new Error(result.type)
  const { save, differences } = result.comparison!
  await rename(other, 1, 'Another name')
  const erased = differences.find(({ here }) => here === 'erased')!
  expect(await codeOf(page.eval((file, save, id) => vaults.run(1, 'bringBack', new Blob([
    Uint8Array.fromBase64(file),
  ]), save, [
    { id, keys: null },
  ]), file, save, erased.id))).toBe('Changed')
  expect(await names(page, 1)).toEqual(before)
})

it('compares a backup by value, and brings back only the chosen version and entries', async () => {
  browser = await start()
  const page = await openApp(browser, { stops: true })
  await create(page, 'Home')
  const worker = await testWorker(page)
  const { file, changed } = await worker.eval(password => workerModules.backups.branching(password), PASSWORD)
  await lock(page, 1)
  expect(await page.eval(file => vaults.openBackup(new Blob([
    Uint8Array.fromBase64(file),
  ])), file)).toEqual({ type: 'locked', number: 1 })
  await unlock(page, 1)
  const result = await page.eval(file => vaults.openBackup(new Blob([
    Uint8Array.fromBase64(file),
  ])), file)
  if (result.type !== 'compare')
    throw new Error(result.type)
  const { save, differences } = result.comparison!
  expect(differences.map(entry => entry.here).sort()).toEqual(['erased', 'inTrash', 'live'])
  expect(JSON.stringify(result)).not.toContain(' value')
  const fields = differences.find(entry => entry.id === changed)!.fields
  expect(fields).toHaveLength(2)
  expect(fields[0]!.number).not.toBe(fields[1]!.number)
  const secrets = await page.eval(async (file, changed, save, fields) => {
    const source = new Blob([
      Uint8Array.fromBase64(file),
    ])
    return await Promise.all(fields.map(({ key }) => vaults.run(1, 'revealCopy', source, save, { id: changed, key, side: 'there' })))
  }, file, changed, save, fields)
  expect(secrets).toEqual(expect.arrayContaining([
    { text: 'left value', otp: null },
    { text: 'right value', otp: null },
  ]))
  const picks = differences.map(({ id, here }) => ({
    id,
    keys: here === 'erased'
      ? null
      : here === 'inTrash'
        ? []
        : [fields[0]!.key],
  }))
  const bring = () => page.eval((file, save, picks) => vaults.run(1, 'bringBack', new Blob([
    Uint8Array.fromBase64(file),
  ]), save, picks), file, save, picks)
  await bring()
  expect(await names(page, 1)).toEqual(['change', 'erase', 'trash'])
  expect(secrets[0]).toMatchObject(await page.eval(id => vaults.run(1, 'secret', id, 'password'), changed))
  expect(await codeOf(bring())).toBe('Changed')
  const earlier = (await page.eval(() => vaults.run(1, 'earlierCopies'))).find(entry => entry.before === 'restore')!
  expect(earlier.readable).toBe(true)
  const old = await page.eval(id => vaults.run(1, 'compare', id), earlier.id)
  const field = old.differences.find(entry => entry.id === changed)!.fields[0]!
  expect(field.inHistory).toBe(true)
  const paused = await stopAt(page, 'under the lock')
  const reading = codeOf(page.eval((source, save, id, key) =>
    vaults.run(1, 'revealCopy', source, save, { id, key, side: 'there' }), earlier.id, old.save, changed, field.key))
  await reached(paused, 'under the lock')
  await lock(page, 1)
  expect(await reading).toBe('NotOpen')
})

it.each([
  'copyNewer',
  'copyDifferent',
  'olderThanMark',
  'missing',
] as const)('recovers from %s with the draft and the other state', async (how) => {
  browser = await start()
  const page = await openApp(browser)
  const { number } = await withKit(page, 'normal')
  await add(page, number, 'first')
  const worker = await testWorker(page)
  const old = await worker.eval(() => workerModules.backups.remember())
  await add(page, number, 'second')
  await picker(page, number)
  await page.eval(() => vaults.run(1, 'putDraft', {
    draft: 'mine',
    entry: null,
    kind: 'password',
    changes: { name: 'Unsaved', secret: 'draft value' },
    start: null,
  }))
  await lock(page, number)
  await worker.eval(how => workerModules.backups.damage(how), how)
  if (how === 'olderThanMark' || how === 'missing') {
    await page.eval(async () => {
      const mark = (await chrome.storage.local.get<Record<string, { count: number }>>('mark-1'))['mark-1']!
      await chrome.storage.local.set({
        'mark-1': { ...mark, count: mark.count + 1 },
      })
    })
  }
  const next = await openApp(browser)
  const shown = await next.eval(() => vaults.storeProblem(1))
  expect(shown).toMatchObject({
    state: how,
    copy: how === 'missing'
      ? { isLast: false }
      : expect.any(Number),
  })
  expect(await codeOf(next.eval(() => vaults.forget(1)))).toBe('Changed')
  const keep = how === 'copyDifferent'
  if (keep) {
    const result = await next.eval(choice => vaults.keepDatabase(choice), shown.choice)
    expect(await unlock(next, 1)).toEqual({ type: 'open' })
    const comparison = await next.eval(id => vaults.run(1, 'compare', id), result.other!)
    expect(comparison.differences[0]!.there.name).toBe('second')
  }
  else {
    const result = await next.eval((choice, password) => vaults.takeSecondCopy(choice, {
      password: modules.toUtf8(password),
    }), shown.choice, PASSWORD)
    expect(result).toMatchObject({ type: 'open', deleted: 0, oldCopyLeft: false })
    if (how !== 'missing')
      expect(await next.eval(id => vaults.run(1, 'compare', id), result.other!)).toHaveProperty('differences')
    expect((await views(next))[0]!.backup.state).toBe('unknown')
  }
  expect(await names(next, 1)).toEqual(keep
    ? ['first']
    : ['first', 'second'])
  const after = await worker.eval(() => workerModules.backups.afterRecovery())
  expect(after.device === old).toBe(keep)
  expect(after.drafts).toEqual([after.device])
  expect(after.both).toBe(true)
  expect(after.mark).toBeNull()
  expect(await next.eval(() => vaults.run(1, 'openDraft', 'mine'))).toMatchObject({
    changes: { secret: 'draft value' },
  })
})

it.each([30, 'everyTime'] as const)('keeps a second copy opened with a normal kit on its page until the new password is saved, then %s', async (lockAfter) => {
  browser = await start()
  const page = await openApp(browser)
  const { number, code } = await withKit(page, 'normal')
  await page.eval((number, lockAfter) => vaults.changeSettings(number, { lockAfter }), number, lockAfter)
  await add(page, number, 'first')
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.remember())
  await add(page, number, 'second')
  await lock(page, number)
  await worker.eval(() => workerModules.backups.damage('copyNewer'))
  const next = await openApp(browser)
  const { choice } = await next.eval(() => vaults.storeProblem(1))
  const isOpenElsewhere = async () => {
    const other = await openApp(browser)
    const [view] = await views(other)
    await other.close()
    return view!.open
  }
  expect(await next.eval((choice, code) => vaults.takeSecondCopy(choice, {
    kit: modules.toUtf8(code),
  }), choice, code)).toMatchObject({ type: 'newPassword', deleted: 0 })
  expect(await isOpenElsewhere()).toBe(false)
  expect(await next.eval(() => vaults.resetPassword(1, modules.toUtf8('the next password')))).toEqual({ deleted: 0, onlyHere: false })
  expect((await views(next))[0]!.open).toBe(true)
  expect(await isOpenElsewhere()).toBe(lockAfter === 30)
  expect(await names(next, 1)).toEqual(['first', 'second'])
})

it.each(['while it is taken', 'before its key is shared'])('says what happened to the copies if the user gives up %s', async (when) => {
  browser = await start()
  const page = await openApp(browser)
  const { number } = await withKit(page, 'normal')
  await add(page, number, 'first')
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.remember())
  await add(page, number, 'second')
  await lock(page, number)
  await worker.eval(() => workerModules.backups.damage('copyNewer'))
  const next = await openApp(browser)
  const { choice } = await next.eval(() => vaults.storeProblem(1))
  expect(await next.eval((choice, password, isLate) => {
    const attempt = new AbortController()
    const local = chrome.storage.local
    const get = local.get.bind(local)
    if (isLate) {
      // The last thing before the key is the interval of the vault.
      Object.defineProperty(local, 'get', {
        value: async (key: string) => {
          const found = await get(key)
          if (String(key) === 'settings-1' && vaults.views.value[0]!.open)
            attempt.abort()
          return found
        },
      })
    }
    const taking = vaults.takeSecondCopy(choice, {
      password: modules.toUtf8(password),
    }, attempt.signal)
    if (!isLate)
      setTimeout(() => attempt.abort(), 50)
    return taking
  }, choice, PASSWORD, when !== 'while it is taken')).toEqual({
    type: 'locked',
    deleted: 0,
    other: expect.any(String),
    oldCopyLeft: false,
    notRemoved: [],
  })
  for (const shown of [next, await openApp(browser)])
    expect((await views(shown))[0]!.open).toBe(false)
  expect(await unlock(next, 1)).toEqual({ type: 'open' })
  expect(await names(next, 1)).toEqual(['first', 'second'])
})

it('forgets a missing vault only after restoring a backup under another number', async () => {
  browser = await start()
  const page = await openApp(browser)
  const { number, code } = await withKit(page, 'normal')
  await add(page, number, 'first')
  const { file } = await picker(page, number)
  const worker = await testWorker(page)
  await lock(page, 1)
  await worker.eval(() => workerModules.store.erase(1))
  const next = await openApp(browser)
  expect(await next.eval(() => vaults.storeProblem(1))).toMatchObject({ state: 'missing', copy: null })
  expect(await next.eval(async (file, code) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
    }, 1)
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    await chrome.storage.local.set({
      'settings-1': { name: 'Example' },
      'tries-1': 3,
    })
    return await preview.restore('Phone', modules.toUtf8('fresh password'))
  }, file, code)).toEqual({
    number: 2,
    deleted: 0,
    hasOther: false,
    oldCopyLeft: false,
    notRemoved: [],
  })
  expect(await next.eval(() => chrome.storage.local.get(['mark-1', 'settings-1', 'tries-1']))).toEqual({})
  expect(await views(await openApp(browser))).toMatchObject([
    { number: 2 },
  ])
  expect(await names(next, 2)).toEqual(['first'])
})

it('keeps a missing vault in view after restoring the backup of another one', async () => {
  browser = await start()
  const page = await openApp(browser)
  await withKit(page, 'normal')
  await add(page, 1, 'mine')
  await picker(page, 1)
  const { number, code } = await withKit(page, 'normal')
  await add(page, number, 'other')
  const { file } = await picker(page, number)
  await lock(page, 1)
  await lock(page, number)
  await (await testWorker(page)).eval(async () => {
    await workerModules.store.erase(1)
    await workerModules.store.erase(2)
  })
  const next = await openApp(browser)
  expect(await next.eval(async (file, code) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
    }, 1)
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    return (await preview.restore('Phone', modules.toUtf8('fresh password'))).number
  }, file, code)).toBe(3)
  expect(await next.eval(() => vaults.storeProblem(1))).toMatchObject({
    state: 'missing',
    exported: {
      at: expect.any(Number),
    },
  })
})

it('compares with the state that was not taken as often as the user wants', async () => {
  browser = await start()
  const page = await openApp(browser)
  await withKit(page, 'normal')
  await add(page, 1, 'first')
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.remember())
  for (const name of ['second', 'third', 'fourth'])
    await add(page, 1, name)
  await lock(page, 1)
  await worker.eval(() => workerModules.backups.damage('copyNewer'))
  const next = await openApp(browser)
  const other = (await next.eval(async () => await vaults.keepDatabase((await vaults.storeProblem(1) as unknown as { choice: never }).choice))).other!
  await unlock(next, 1)
  for (const left of [3, 2, 1, 0]) {
    expect(await next.eval(async (source) => {
      const { save, differences } = await vaults.run(1, 'compare', source)
      if (differences.length) {
        await vaults.run(1, 'bringBack', source, save, [
          { id: differences[0]!.id, keys: null },
        ])
      }
      return differences.length
    }, other)).toBe(left)
  }
  expect((await names(next, 1)).toSorted()).toEqual(['first', 'fourth', 'second', 'third'])
})

it('keeps an ordinary earlier copy as long as the user takes something from it', async () => {
  browser = await start()
  const page = await openApp(browser)
  await create(page, 'Home')
  for (const name of ['first', 'second', 'third', 'fourth'])
    await add(page, 1, name)
  const [ids, source] = await page.eval(async () => {
    const ids = vaults.entries(1).value.map(({ id }) => id)
    await vaults.run(1, 'trash', ids)
    await vaults.run(1, 'eraseEntries', ids, false)
    // From before the entries went to the trash
    return [ids, (await vaults.run(1, 'earlierCopies')).at(-2)!.id] as const
  })
  expect(ids).toHaveLength(4)
  for (const left of [4, 3, 2, 1, 0]) {
    expect(await page.eval(async (source) => {
      const { save, differences } = await vaults.run(1, 'compare', source)
      if (differences.length) {
        await vaults.run(1, 'bringBack', source, save, [
          { id: differences[0]!.id, keys: null },
        ])
      }
      return differences.length
    }, source)).toBe(left)
  }
})

it('refuses other vaults, damaged files and later formats', async () => {
  browser = await start()
  const page = await openApp(browser)
  await create(page, 'Home')
  await create(page, 'Work')
  const { file } = await picker(page, 1)
  expect(await codeOf(page.eval(file => vaults.run(2, 'compare', new Blob([
    Uint8Array.fromBase64(file),
  ])), file))).toBe('WrongPlace')
  for (const newer of [true, false]) {
    expect(await codeOf(page.eval((file, newer) => {
      const bytes = Uint8Array.fromBase64(file)
      bytes[newer
        ? 6
        : bytes.length - 1]! ^= 1
      return vaults.openBackup(new Blob([bytes]))
    }, file, newer))).toBe(newer ? 'NeedsNewerVersion' : 'Damaged')
  }
})

it('cancels before saving, and a download counts only once the user has chosen it again', async () => {
  browser = await start()
  const page = await openApp(browser)
  const { number } = await withKit(page, 'normal')
  await add(page, number, 'first')
  const result = await page.eval(async () => {
    window.showSaveFilePicker = async () => {
      throw new DOMException('Cancelled', 'AbortError')
    }
    const cancelled = await modules.exportBackup(vaults, 1)
    window.showSaveFilePicker = undefined
    let downloaded = ''
    HTMLAnchorElement.prototype.click = function () {
      downloaded = this.download
    }
    const handed = await modules.exportBackup(vaults, 1)
    if (handed?.state !== 'handed')
      throw new Error('Not handed over')
    const { file } = handed.written!
    const check = (bytes: Uint8Array<ArrayBuffer>) => modules.checkDownload(vaults, 1, handed.written!, new File([bytes], 'chosen.y3p'))
    const stateOf = () => vaults.views.value[0]!.backup.state
    const states = [
      stateOf(),
    ]
    const partly = await check(file.slice(0, -1))
    states.push(stateOf())
    const whole = await check(file.slice())
    return {
      cancelled,
      state: handed.state,
      file: handed.file,
      downloaded,
      partly,
      whole,
      states,
    }
  })
  expect(result.cancelled).toBeNull()
  expect(result.downloaded).toMatch(/^y3p-.*\.y3p$/)
  expect(result).toMatchObject({
    state: 'handed',
    file: result.downloaded,
    partly: false,
    whole: true,
    states: ['none', 'none'],
  })
  await expect.poll(async () => (await views(page))[0]!.backup.state).toBe('fine')

  // Chrome has emptied the chosen file by then.
  const whileLocked = () => codeOf(page.eval(() => {
    window.showSaveFilePicker = async () => {
      await vaults.lock(1)
      return await (await navigator.storage.getDirectory()).getFileHandle('locked', { create: true })
    }
    return modules.exportBackup(vaults, 1)
  }))
  expect(await whileLocked()).toBe('WriteBackup')
  // Now it is locked before the picker opens.
  expect(await whileLocked()).toBe('NotOpen')
})

it('does not count on a backup whose file the picker emptied, if the vault locks there', async () => {
  browser = await start()
  const page = await openApp(browser)
  const { number } = await withKit(page, 'normal')
  await add(page, number, 'first')
  await picker(page, number)
  expect((await views(page))[0]!.backup.state).toBe('fine')
  expect(await codeOf(page.eval(() => {
    window.showSaveFilePicker = async () => {
      await vaults.lock(1)
      return await (await navigator.storage.getDirectory()).getFileHandle('locked', { create: true })
    }
    return modules.exportBackup(vaults, 1)
  }))).toBe('WriteBackup')
  await unlock(page, number)
  expect((await views(page))[0]!.backup.state).toBe('unknown')
  await picker(page, number)
  expect((await views(page))[0]!.backup.state).toBe('fine')
})

async function interrupt(page: Page, name: string, event: 'computer' | 'pagehide') {
  await expect.poll(() => page.eval(async name => (await navigator.locks.query()).pending?.some(lock => lock.name === name), name)).toBe(true)
  await page.eval(async (event) => {
    if (event === 'pagehide') {
      dispatchEvent(new PageTransitionEvent('pagehide'))
    }
    else {
      const sender = new BroadcastChannel('y3p')
      const listener = new BroadcastChannel('y3p')
      await new Promise<void>((resolve) => {
        listener.onmessage = ({ data }) => data.computer && resolve()
        sender.postMessage({ computer: 'locked' })
      })
      listener.close()
      sender.close()
    }
    dispatchEvent(new Event('resume-test'))
  }, event)
}

it.each(['computer', 'pagehide'] as const)('cancels a pending lookup on %s and wipes the kit', async (event) => {
  browser = await start()
  const page = await openApp(browser)
  const { number, code } = await withKit(page, 'normal')
  const { file } = await picker(page, number)
  await lock(page, number)
  await (await testWorker(page)).eval(() => workerModules.store.erase(1))
  const next = await openApp(browser)
  await (await vaultWorker(next)).eval(() => {
    const read = Blob.prototype.arrayBuffer
    Blob.prototype.arrayBuffer = async function () {
      return await navigator.locks.request('lookup', () => read.call(this))
    }
  })
  const opening = next.eval(async (file, code) => {
    const kit = modules.toUtf8(code)
    let opening
    await navigator.locks.request('lookup', async () => {
      opening = vaults.openBackup(new Blob([
        Uint8Array.fromBase64(file),
      ]), { kit }).then(result => result.type, error => error.code)
      await new Promise(resolve => addEventListener('resume-test', resolve))
    })
    return {
      result: await opening,
      wiped: kit.every(byte => !byte),
    }
  }, file, code)
  await interrupt(next, 'lookup', event)
  expect(await opening).toEqual({ result: 'NotOpen', wiped: true })
})

it.each(['beat', 'vault-1', 'open', 'publish'])('keeps an unmarked copy locked if the computer locks while waiting for %s', async (pause) => {
  browser = await start()
  const page = await openApp(browser)
  await create(page, 'Home')
  await lock(page, 1)
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.damage('missing'))
  await page.eval(() => chrome.storage.local.remove('mark-1'))
  const next = await openApp(browser)
  const shown = await next.eval(() => vaults.storeProblem(1))
  expect(shown).toMatchObject({
    state: 'missing',
    copy: expect.any(Object),
  })
  const recovery = codeOf(next.eval(async (choice, password, pause) => {
    if (pause === 'beat') {
      const session = chrome.storage.session
      const get = session.get.bind(session)
      Object.defineProperty(session, 'get', {
        configurable: true,
        value(key: string) {
          if (key !== 'beat')
            return get(key)
          Object.defineProperty(session, 'get', { value: get })
          return navigator.locks.request('beat', () => get(key))
        },
      })
    }
    if (pause === 'open') {
      const send = Worker.prototype.postMessage
      Worker.prototype.postMessage = function (job, transfer) {
        const options = Array.isArray(transfer)
          ? { transfer }
          : transfer
        if (job.name === 'open')
          void navigator.locks.request('open', () => send.call(this, job, options))
        else
          send.call(this, job, options)
      }
    }
    if (pause === 'publish') {
      const session = chrome.storage.session
      const set = session.set.bind(session)
      Object.defineProperty(session, 'set', {
        configurable: true,
        async value(items: Record<string, unknown>) {
          await set(items)
          if ('open-1' in items)
            await navigator.locks.request('publish', () => {})
        },
      })
    }
    let recovery
    await navigator.locks.request(pause, async () => {
      recovery = vaults.takeSecondCopy(choice, {
        password: modules.toUtf8(password),
      })
      await new Promise(resolve => addEventListener('resume-test', resolve))
    })
    return await recovery
  }, shown.choice, PASSWORD, pause))
  await interrupt(next, pause, 'computer')
  // The copy was saved before the lock.
  expect(await recovery).toMatchObject({ type: 'locked', deleted: 0, other: null })
  expect(await next.eval(() => chrome.storage.session.get('open-1'))).toEqual({})
  expect(await views(next)).toMatchObject([
    { number: 1, open: false },
  ])
})

it('does not archive a lagging second copy with an earlier password', async () => {
  browser = await start()
  const page = await openApp(browser)
  await create(page, 'Home')
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.remember())
  await changePassword(page, 1, 'new password')
  await lock(page, 1)
  const earlier = await worker.eval(() => workerModules.backups.earlierFiles())
  expect(earlier).toHaveLength(1)
  await worker.eval(() => workerModules.backups.rollBackFiles())
  await page.eval(() => chrome.storage.local.set({
    'mark-1': { count: 3, id: '03', exported: null },
  }))
  const next = await openApp(browser)
  const shown = await next.eval(() => vaults.storeProblem(1))
  expect(shown).toMatchObject({ state: 'olderThanMark', copy: null })
  expect(await next.eval(choice => vaults.keepDatabase(choice), shown.choice)).toMatchObject({ other: null, oldCopyLeft: false })
  expect(await worker.eval(() => workerModules.backups.afterRecovery())).toMatchObject({ both: true })
  expect(await unlock(next, 1, 'new password')).toEqual({ type: 'open' })
  expect(await worker.eval(() => workerModules.backups.earlierFiles())).toEqual(earlier)
})

it('uses the supplied strict kit without confirming the newer normal kit', async () => {
  browser = await start()
  const page = await openApp(browser)
  const worker = await testWorker(page)
  const backup = await worker.eval(password => workerModules.backups.changedKit(password), PASSWORD)
  const result = await page.eval(async ({ file, code }, password) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
      password: modules.toUtf8(password),
    })
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    const { number } = await preview.restore('Phone', preview.needsPassword
      ? modules.toUtf8('another password')
      : undefined)
    return { needsPassword: preview.needsPassword, number }
  }, backup, PASSWORD)
  expect.soft(result.needsPassword).toBe(false)
  expect.soft((await views(page))[0]!.backup).toEqual({ state: 'none', kitSaved: false })
  await lock(page, result.number)
  expect(await unlock(page, result.number)).toEqual({ type: 'open' })
})

it('closes an opened backup after 5 minutes, also if the computer slept meanwhile', async () => {
  browser = await start()
  const page = await openApp(browser)
  const worker = await testWorker(page)
  const backup = await worker.eval(password => workerModules.backups.changedKit(password), PASSWORD)
  const open = () => page.eval(async ({ file, code }, password) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
      password: modules.toUtf8(password),
    })
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    Object.assign(globalThis, { preview })
  }, backup, PASSWORD)
  const isClosed = () => page.eval(() => {
    document.dispatchEvent(new Event('visibilitychange'))
    return (globalThis as any).preview.signal.aborted as boolean
  })
  await open()
  await moveClock(page, 5 * 60_000 - 20_000)
  expect(await isClosed()).toBe(false)
  await moveClock(page, 25_000)
  expect(await isClosed()).toBe(true)
  await open()
  await moveClock(page, 5 * 60_000 + 1000)
  expect(await codeOf(page.eval(() => (globalThis as any).preview.restore('Phone')))).toBe('NotOpen')
  expect(await views(page)).toEqual([])
})

it.each(['UnknownError', 'NotReadableError'])('preserves history on a read failure during a password change, %s', async (error) => {
  browser = await start()
  const page = await openApp(browser)
  const number = await create(page, 'Home')
  await add(page, number, 'first')
  await add(page, number, 'second')
  const worker = await testWorker(page)
  const before = await worker.eval(() => workerModules.backups.originals())
  expect(before.history.length).toBeGreaterThan(0)
  await (await vaultWorker(page)).eval((error) => {
    const { get } = IDBObjectStore.prototype
    IDBObjectStore.prototype.get = function (key) {
      if (this.name !== 'copies')
        return get.call(this, key)
      if (error === 'NotReadableError')
        IDBObjectStore.prototype.get = get
      const request = new EventTarget() as IDBRequest
      Object.defineProperty(request, 'error', {
        value: new DOMException('', error),
      })
      queueMicrotask(() => request.onerror?.(new Event('error')))
      return request
    }
  }, error)
  const result = await codeOf(changePassword(page, 1, 'another password'))
  if (error === 'NotReadableError') {
    expect(result).toBe(0)
    // The replaced row joins the rewritten history.
    expect(await worker.eval(() => workerModules.backups.earlierFiles())).toHaveLength(before.history.length + 1)
  }
  else {
    expect(result).toBe('Closed')
    expect(await worker.eval(() => workerModules.backups.originals())).toEqual(before)
  }
})

it.each([
  'intact',
  'settings',
  'pending',
  'race',
  'history',
  'survivor',
] as const)('restores a missing row with a surviving copy, case %s', async (scenario) => {
  browser = await start()
  const page = await openApp(browser)
  const { number, code } = await withKit(page, 'strict')
  if (scenario !== 'pending' && scenario !== 'settings')
    await changeSettings(page, number, { lockAfter: 'everyTime' })
  await add(page, number, 'first')
  const { file } = await picker(page, number)
  await add(page, number, 'later')
  await changePassword(page, 1, 'forgotten password')
  await lock(page, number)
  const worker = await testWorker(page)
  if (scenario === 'history' || scenario === 'survivor')
    await worker.eval(which => workerModules.backups.damageRestore(which), scenario)
  await worker.eval(() => workerModules.backups.damage('missing'))
  const original = await worker.eval(() => workerModules.backups.originals())
  const next = await openApp(browser, { isBlind: scenario === 'pending' })
  if (scenario === 'pending') {
    // The change is on disk, but this page hasn't heard of it yet.
    await page.eval(() => chrome.storage.local.set({
      'settings-1': { lockAfter: 'everyTime' },
    }))
    expect(await next.eval(() => vaults.settings(1).value.lockAfter)).toBe(30)
  }
  if (scenario === 'settings') {
    await next.eval(() => {
      const local = chrome.storage.local
      const get = local.get.bind(local)
      Object.defineProperty(local, 'get', {
        value: (key: string) => String(key) === 'settings-1'
          ? Promise.reject(new Error('Cannot read settings'))
          : get(key),
      })
    })
  }
  const shown = await next.eval(() => vaults.storeProblem(1))
  expect(shown).toMatchObject({
    state: 'missing',
    copy: expect.any(Object),
  })
  expect(await next.eval(file => vaults.openBackup(new Blob([
    Uint8Array.fromBase64(file),
  ]), undefined, 1), file)).toEqual({ type: 'kit' })
  const result = await codeOf(next.eval(async ({ file, code, password, race, choice }) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
      password: modules.toUtf8(password),
    }, 1)
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    if (race) {
      const recovered = await vaults.takeSecondCopy(choice, {
        password: modules.toUtf8('forgotten password'),
      })
      if (recovered.type !== 'open')
        throw new Error(recovered.type)
    }
    return await preview.restore('Phone')
  }, {
    file,
    code,
    password: PASSWORD,
    race: scenario === 'race',
    choice: shown.choice,
  }))
  if (scenario === 'survivor') {
    expect(result).toBe('Damaged')
    expect(await worker.eval(() => workerModules.backups.originals())).toEqual(original)
    return
  }
  if (scenario === 'race') {
    expect(result).toBe('Changed')
    expect(await names(next, number)).toEqual(['first', 'later'])
  }
  else {
    expect(result).toEqual({
      number,
      deleted: scenario === 'history'
        ? 1
        : 0,
      hasOther: true,
      oldCopyLeft: false,
      notRemoved: [],
    })
    expect(await worker.eval(() => workerModules.backups.earlierFiles())).not.toContain('AQ==')
    expect(await names(next, number)).toEqual(['first'])
    const earlier = (await next.eval(() => vaults.run(1, 'earlierCopies'))).find(copy => copy.before === 'damage')!
    const comparison = await next.eval(id => vaults.run(1, 'compare', id), earlier.id)
    expect(comparison.differences.map(entry => entry.there.name)).toEqual(['later'])
  }
  expect(await views(await openApp(browser))).toMatchObject([
    { number, open: false },
  ])
  await next.close()
  expect(await views(await openApp(browser))).toMatchObject([
    { number, open: false },
  ])
})

it('ignores a forgotten number even if its second copy becomes readable again', async () => {
  browser = await start()
  const page = await openApp(browser)
  const { number, code } = await withKit(page, 'normal')
  const { file } = await picker(page, number)
  const worker = await testWorker(page)
  await lock(page, number)
  await worker.eval(async () => {
    await workerModules.backups.remember()
    await workerModules.store.erase(1)
  })
  const next = await openApp(browser)
  await next.eval(() => vaults.forget(1))
  await worker.eval(() => workerModules.backups.rollBackFiles())
  expect(await next.eval(async (file, code) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
    })
    if (preview.type !== 'restore')
      return preview.type
    return await preview.restore('Phone', modules.toUtf8('fresh password'))
  }, file, code)).toEqual({
    number: 2,
    deleted: 0,
    hasOther: false,
    oldCopyLeft: false,
    notRemoved: [],
  })
  expect(await views(await openApp(browser))).toMatchObject([
    { number: 2 },
  ])
})

it.each(['row', 'copy'] as const)('rejects a choice after the %s changed under the same verdict', async (changed) => {
  browser = await start()
  const page = await openApp(browser)
  await create(page, 'Home')
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.remember())
  await add(page, 1, 'later')
  await lock(page, 1)
  await worker.eval(() => workerModules.backups.damage('copyNewer'))
  await page.eval(() => chrome.storage.local.remove('mark-1'))
  const next = await openApp(browser)
  const shown = await next.eval(() => vaults.storeProblem(1))
  expect(shown.state).toBe('copyNewer')
  await worker.eval(changed => workerModules.backups.replaceSave(changed), changed)
  const result = changed === 'row'
    ? next.eval(choice => vaults.keepDatabase(choice), shown.choice)
    : next.eval((choice, password) => vaults.takeSecondCopy(choice, {
        password: modules.toUtf8(password),
      }), shown.choice, PASSWORD)
  expect(await codeOf<unknown>(result)).toBe('Changed')
  expect(await next.eval(() => vaults.storeProblem(1))).toMatchObject({ state: 'copyNewer' })
})

it('warns when each branch changed the password once', async () => {
  browser = await start()
  const page = await openApp(browser)
  await create(page, 'Home')
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.remember())
  await changePassword(page, 1, 'first password')
  await lock(page, 1)
  // The database went back while neither a mark nor the files were available.
  await worker.eval(() => workerModules.backups.fork())
  await page.eval(() => chrome.storage.local.remove('mark-1'))
  expect(await unlock(page, 1)).toEqual({ type: 'open' })
  await changePassword(page, 1, 'second password')
  await lock(page, 1)
  await worker.eval(() => workerModules.backups.rollBackFiles())
  const next = await openApp(browser)
  expect(await next.eval(() => vaults.storeProblem(1))).toMatchObject({ state: 'copyDifferent', oldKey: 'password' })
})

it('shows a genuine read-only backup without creating a vault', async () => {
  const core = await loadCore()
  const { vault, kit } = core.createVault({
    password: toUtf8(PASSWORD),
    deviceName: 'Laptop',
    vaultName: 'Home',
    setting: 'lowMemory',
    kit: 'normal',
    clock: { storageMs: null, jumpedMs: 0n },
  })
  vault.addEntry('password', [
    { type: 'name', value: 'Only here' },
    {
      type: 'password',
      value: toUtf8('hidden value'),
    },
  ])
  vault.addEntry('code', [
    { type: 'name', value: 'Account' },
    {
      type: 'otp',
      secret: new Uint8Array(20).fill(7),
      algorithm: 'sha1',
      digits: 6,
      period: 30,
    },
  ])
  const file = forge(vault.seal(null).file, vault.sessionKey(), 2)
  browser = await start()
  const page = await openApp(browser)
  const preview = await page.eval(async (file, code) => {
    const shown = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
    })
    if (shown.type !== 'readOnly')
      throw new Error(shown.type)
    const { id } = shown.entries.find(entry => entry.kind === 'password')!
    const secret = await shown.show(id, 'password')
    const otp = await shown.show(shown.entries.find(entry => entry.kind === 'code')!.id)
    dispatchEvent(new PageTransitionEvent('pagehide'))
    return {
      vault: shown.vault,
      entries: shown.entries,
      otp,
      closed: shown.signal.aborted,
      canRestore: 'restore' in shown,
      secret,
      after: await shown.show(id, 'password').catch(error => error.code),
    }
  }, file.toBase64(), kit!.code)
  expect(preview).toMatchObject({
    vault: 'Home',
    entries: expect.arrayContaining([
      expect.objectContaining({ name: 'Only here', canEdit: false }),
      expect.objectContaining({ name: 'Account', canEdit: false, period: 30 }),
    ]),
    otp: {
      code: expect.stringMatching(/^\d{6}$/),
    },
    closed: true,
    canRestore: false,
    secret: { text: 'hidden value' },
    after: 'NotOpen',
  })
  expect(JSON.stringify(preview.entries)).not.toContain('hidden value')
  expect(await views(await openApp(browser))).toEqual([])
  expect(await (await testWorker(page)).eval(() => workerModules.store.numbers())).toEqual([])
})

it('remembers a secret without the extra lock beside a restored vault that has it, until the key is there', async () => {
  browser = await start()
  const page = await openApp(browser)
  const { number, code } = await withKit(page, 'strict')
  await add(page, number, 'first')
  await add(page, number, 'second')
  const { file } = await picker(page, number)
  await lock(page, number)
  const worker = await testWorker(page)
  await worker.eval(() => workerModules.backups.damage('missing'))

  // Another device has locked one of them.
  const core = await loadCore()
  const credential = () => ({
    type: 'kit' as const,
    code: toUtf8(code),
    password: toUtf8(PASSWORD),
  })
  const { vault } = core.restoreBackup({
    file: Uint8Array.fromBase64(file),
    credential: credential(),
    deviceName: 'Tablet',
    clock: { storageMs: null, jumpedMs: 0n },
  })
  const { id } = vault.list().find(({ name }) => name === 'first')!
  vault.lockEntry(vault.openLock({
    credential: credential(),
  }).entry(id))

  const next = await openApp(browser)
  await next.eval(async (file, code, password) => {
    const preview = await vaults.openBackup(new Blob([
      Uint8Array.fromBase64(file),
    ]), {
      kit: modules.toUtf8(code),
      password: modules.toUtf8(password),
    }, 1)
    if (preview.type !== 'restore')
      throw new Error(preview.type)
    await preview.restore('Phone')
  }, vault.seal(null).file.toBase64(), code, PASSWORD)
  const unsealed = () => next.eval(() => vaults.entries(1).value.filter(entry => entry.unsealedHere).map(({ name }) => name))
  expect(await unsealed()).toEqual(['first'])
  await next.eval(async (id, password) => {
    await vaults.openEntry(1, id, {
      password: modules.toUtf8(password),
    })
    await vaults.closeEntry(1, id)
  }, id.toHex(), PASSWORD)
  await expect.poll(unsealed, { timeout: 15_000 }).toEqual([])
})
