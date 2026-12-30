import type { Loss } from '@local/app/store/save'
import type { Browser, Context } from '@local/browser-tests'
import type { Kind } from './store-help'
import { cpSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, truncateSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileOf } from '@local/app/store/testing'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { SIZE } from './page/store'
import { add, begin, breakDatabase, everything, KINDS, look, openPage, profileFolder, saved, start } from './store-help'

// The store in the test build, with a profile that was damaged while Chrome was closed.

function copyProfile(from: string, to: string) {
  return cpSync(from, to, {
    recursive: true,
    preserveTimestamps: true,
    filter: file => !/Singleton|Cache|DevTools/.test(file),
  })
}

/** The files in a folder of a profile. */
function filesIn(profile: string, folder: string, name = /./): string[] {
  const files = readdirSync(path.join(profile, 'Default', folder), { recursive: true, withFileTypes: true })
    .filter(file => file.isFile() && name.test(file.name))
    .map(file => path.join(file.parentPath, file.name))
  expect(files, folder).not.toEqual([])
  return files
}

/** Overwrites a part of each file. */
function spoil(files: string[], from = 0, to = 1): void {
  for (const file of files) {
    const bytes = readFileSync(file)
    for (let at = Math.floor(from * bytes.length); at < Math.floor(to * bytes.length); at++)
      bytes[at]! ^= 0xA5
    writeFileSync(file, bytes)
  }
}

const cut = (files: string[], part: number) => files.forEach(file => truncateSync(file, Math.floor(statSync(file).size * part)))
const remove = (files: string[]) => files.forEach(file => rmSync(file))
function removeFolder(profile: string, folder: string) {
  return rmSync(path.join(profile, 'Default', folder), { recursive: true })
}

describe.each(['SQLite', 'LevelDB'] as const)('with %s', (kind) => {
  const folders = {
    /** Closed after the third save, or killed. */
    closed: '',
    killed: '',
    /** Its database after the first save. */
    early: '',
  }
  beforeAll(async () => {
    const make = () => mkdtempSync(path.join(tmpdir(), 'y3p-store-'))
    const base = make()
    const browser = await launch({
      extension: 'test',
      chrome: 'current',
      args: KINDS[kind],
      profile: base,
    })
    const { worker } = await openPage(browser)
    await worker.eval(() => workerModules.store.create('first'))
    await browser.close()
    expect(filesIn(base, 'IndexedDB', /^CURRENT$|^\w{40,}$/).map(file => /leveldb/.test(file))).toEqual([kind === 'LevelDB'])

    folders.early = make()
    cpSync(path.join(base, 'Default/IndexedDB'), folders.early, { recursive: true })
    for (const end of ['closed', 'killed'] as const) {
      folders[end] = make()
      copyProfile(base, folders[end])
      const browser = await launch({
        extension: 'test',
        chrome: 'current',
        args: KINDS[kind],
        profile: folders[end],
      })
      const { worker } = await openPage(browser)
      await add(worker, 'second')
      expect(await add(worker, 'third')).toEqual(saved(3))
      await (end === 'closed'
        ? browser.close()
        : browser.kill())
    }
    rmSync(base, { recursive: true, force: true })
  })
  afterAll(() => Object.values(folders).forEach(folder => folder && rmSync(folder, { recursive: true, force: true })))

  function goBack(profile: string): void {
    removeFolder(profile, 'IndexedDB')
    cpSync(folders.early, path.join(profile, 'Default/IndexedDB'), { recursive: true })
  }

  /** A copy of the profile, damaged by a test. */
  async function startDamaged(damage: (profile: string) => void, from: 'closed' | 'killed' = 'closed'): Promise<{ browser: Browser, profile: string }> {
    const profile = profileFolder()
    copyProfile(folders[from], profile)
    damage(profile)
    return { browser: await start(kind, { profile }), profile }
  }

  /** Opens it, also a second time if Chrome found the damage only while reading. */
  async function openDamaged(worker: Context): Promise<string> {
    for (let i = 0; ; i++) {
      const opened = await worker.eval(() => workerModules.store.open())
      if (opened !== 'open')
        return opened
      try {
        return (await look(worker)).verdict
      }
      catch (error) {
        if (i === 2)
          throw error
      }
    }
  }

  const database = (profile: string, name?: RegExp) => filesIn(profile, 'IndexedDB', name)
  const files = (profile: string) => filesIn(profile, 'File System', /^\d{8}$/)

  function spoilNewestFile(profile: string): void {
    const [newest] = files(profile).toSorted((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)
    spoil([newest!], 0.4, 0.5)
  }

  interface Damage {
    expected: string
    damage: (profile: string) => void
    from?: 'closed' | 'killed'
  }
  const gives = (expected: string, damage: Damage['damage'], from?: 'killed'): Damage => ({ expected, damage, from })

  const both: Record<string, Damage> = {
    'nothing': gives('fine', () => {}),
    'nothing, after a crash': gives('fine', () => {}, 'killed'),
    'no database': gives('missing', profile => removeFolder(profile, 'IndexedDB')),
    'no database, and the newest file is not whole': gives('missing', (profile) => {
      removeFolder(profile, 'IndexedDB')
      spoilNewestFile(profile)
    }),
    'a database that went back': gives('copyNewer', goBack),
    'a database that went back, and the newest file is not whole': gives('olderThanMark', (profile) => {
      goBack(profile)
      spoilNewestFile(profile)
    }),
    'a database that went back, and no files': gives('olderThanMark', (profile) => {
      goBack(profile)
      removeFolder(profile, 'File System')
    }),
    'no files': gives('copyBehind', profile => removeFolder(profile, 'File System')),
    'files that are not whole': gives('copyBehind', profile => spoil(files(profile), 0.4, 0.5)),
    'a damaged list of files': gives('copyBehind', profile => spoil(filesIn(profile, 'File System/000/t/Paths'))),
    'no quota database': gives('fine', profile => removeFolder(profile, 'WebStorage')),
  }
  /** LevelDB keeps large values in files of their own. */
  const large = /^[0-9a-f]+$/
  const tables = /\.(?:log|ldb)$/
  const ofKind: Record<Kind, Record<string, Damage>> = {
    SQLite: {
      'a damaged header': gives('CannotOpen', profile => spoil(database(profile), 0, 0.0001)),
      'only noise': gives('CannotOpen', profile => spoil(database(profile))),
      'an empty file': gives('missing', profile => cut(database(profile), 0)),
      'a file without its end': gives('missing', profile => cut(database(profile), 0.2)),
      'noise in all large values': gives('missing', profile => spoil(database(profile), 0.1, 1)),
      'no journal after a crash': gives('copyNewer', profile => remove(database(profile, /-wal$/)), 'killed'),
      'a damaged journal after a crash': gives('copyNewer', profile => spoil(database(profile, /-wal$/), 0.5, 0.55), 'killed'),
    },
    LevelDB: {
      'no MANIFEST': gives('CannotOpen', profile => remove(database(profile, /^MANIFEST/))),
      'a damaged MANIFEST': gives('missing', profile => spoil(database(profile, /^MANIFEST/))),
      'a damaged CURRENT': gives('missing', profile => spoil(database(profile, /^CURRENT$/))),
      'no logs and tables': gives('missing', profile => remove(database(profile, tables))),
      'damaged logs and tables': gives('missing', profile => spoil(database(profile, tables), 0.4, 0.6)),
      'cut logs and tables': gives('missing', profile => cut(database(profile, tables), 0.5)),
      'no large values': gives('missing', profile => remove(database(profile, large))),
      'damaged large values': gives('missing', profile => spoil(database(profile, large), 0.4, 0.5)),
    },
  }

  it.each(Object.entries({
    ...both,
    ...ofKind[kind],
  }))('%s: the right verdict, and then a working vault', async (_what, { expected, damage, from }) => {
    const { browser } = await startDamaged(damage, from)
    const { worker } = await openPage(browser, { opens: false })
    let verdict = await openDamaged(worker)
    expect(verdict).toBe(expected)
    if (verdict === 'CannotOpen') {
      expect(await worker.eval(() => workerModules.store.stopTrying(true))).toBe('replace')
      const place = await worker.eval(() => workerModules.store.replace())
      expect(place).toEqual(kind === 'SQLite'
        ? { type: 'default', name: 'y3p-2' }
        : { type: 'bucket', name: 'y3p' })
      verdict = (await look(worker)).verdict
      expect(verdict).toBe('fine')
    }
    const found = await look(worker)

    let count = 3
    if (verdict !== 'fine' && verdict !== 'copyBehind') {
      // However often the user tries, nothing is written.
      const before = await everything(worker)
      for (let i = 0; i < 10; i++)
        expect(await add(worker, `try ${i}`)).toBe(verdict)
      expect(await begin(worker)).toBe(verdict)
      expect(await everything(worker)).toEqual(before)

      const take = found.copy ? 'copy' : 'row'
      expect(await worker.eval((seen, take) => workerModules.store.settle(seen as never, take as never), verdict, take)).toEqual(saved(++count))
      // The other state is still here.
      const { row, copies } = await everything(worker)
      expect(row!.names.slice(0, -1)).toEqual(found[take]!.names)
      if (found.copy && found.row)
        expect(copies.at(-1)).toEqual({ names: found.row.names, before: 'damage' })
    }
    for (let i = 0; i < 10; i++)
      expect(await add(worker, `more ${i}`)).toEqual(saved(++count))
    const { verdict: last, row } = await look(worker)
    expect(last).toBe('fine')
    expect(row!.names.filter(name => name.startsWith('more'))).toHaveLength(10)
  })

  it('goes on with the database if the user takes that, and keeps the newer copy', async () => {
    const { browser } = await startDamaged(goBack)
    const { worker } = await openPage(browser)
    expect(await worker.eval(() => workerModules.store.settle('copyNewer', 'row'))).toEqual(saved(4))
    const { row, files, copies } = await everything(worker)
    expect(row!.names).toEqual(['first', 'took row, not third'])
    expect(files).toEqual([row, row])
    expect(copies).toEqual([
      {
        names: ['first', 'second', 'third'],
        before: 'damage',
      },
    ])
    // Also after some more saves.
    for (let i = 0; i < 5; i++)
      await add(worker, `more ${i}`)
    expect((await everything(worker)).copies).toContainEqual(copies[0])
  })

  it('keeps both if somebody went on with the older one, with as many saves', async () => {
    // Nothing told this store that its database had gone back: neither the files nor the mark were there.
    const { browser, profile } = await startDamaged((profile) => {
      goBack(profile)
      removeFolder(profile, 'File System')
    })
    const { worker } = await openPage(browser)
    await worker.eval(() => workerModules.store.forgetMark())
    await add(worker, 'other second')
    expect(await add(worker, 'other third')).toEqual(saved(3))
    await browser.close()
    removeFolder(profile, 'File System')
    cpSync(path.join(folders.closed, 'Default/File System'), path.join(profile, 'Default/File System'), { recursive: true })

    const { worker: after } = await openPage(await start(kind, { profile }))
    expect((await look(after)).verdict).toBe('copyDifferent')
    for (let i = 0; i < 4; i++)
      expect(await add(after, `try ${i}`)).toBe('copyDifferent')
    expect(await after.eval(() => workerModules.store.settle('copyDifferent', 'copy'))).toEqual(saved(4))
    const { row, copies } = await everything(after)
    expect(row!.names).toEqual([
      'first',
      'second',
      'third',
      'took copy, not other third',
    ])
    expect(copies.at(-1)).toEqual({
      names: ['first', 'other second', 'other third'],
      before: 'damage',
    })
  })

  it('settles only what the user has seen, and once', async () => {
    const { browser } = await startDamaged(goBack)
    const { worker } = await openPage(browser)
    const { worker: other } = await openPage(browser)
    const settle = (worker: Context, seen: string) =>
      worker.eval(seen => workerModules.store.settle(seen as never, 'copy'), seen)
    expect(await settle(worker, 'copyDifferent')).toBe('Changed')
    const results = await Promise.all([
      settle(worker, 'copyNewer'),
      settle(other, 'copyNewer'),
    ])
    expect(results).toContainEqual(saved(4))
    expect(results).toContain('Changed')
    expect(await settle(worker, 'fine')).toBe('Changed')
    expect((await look(other)).verdict).toBe('fine')
  })

  it('has nothing to take if there is only a mark', async () => {
    const { browser } = await startDamaged((profile) => {
      removeFolder(profile, 'IndexedDB')
      removeFolder(profile, 'File System')
    })
    const { worker } = await openPage(browser)
    expect(await look(worker)).toEqual({ verdict: 'missing', row: null, copy: null })
    expect(await begin(worker)).toBe('missing')
    for (const take of ['row', 'copy'] as const)
      expect(await worker.eval(take => workerModules.store.settle('missing', take), take)).toBe('missing')
  })

  it('says that a vault is missing also without a mark, if something of it is left', async () => {
    const { browser } = await startDamaged((profile) => {
      removeFolder(profile, 'IndexedDB')
      spoil(files(profile), 0.4, 0.5)
    })
    const { worker } = await openPage(browser)
    await worker.eval(() => workerModules.store.forgetMark())
    expect(await worker.eval(() => workerModules.store.numbers())).toEqual([1])
    expect(await worker.eval(() => workerModules.store.secondCopyNumbers())).toEqual([])
    expect(await worker.eval(() => workerModules.store.secondCopy())).toBeNull()
    expect(await begin(worker)).toBe('missing')
    expect(await worker.eval(() => workerModules.store.create('new'))).toBe(2)
  })

  it('leaves nothing with the old password if the database went back to before the new one', async () => {
    const { browser, profile } = await startDamaged(() => {})
    const { worker } = await openPage(browser)
    await add(worker, 'fourth', { password: true, copies: 'again', replaced: null })
    await browser.close()
    goBack(profile)

    const { worker: after } = await openPage(await start(kind, { profile }))
    expect(await look(after)).toMatchObject({
      verdict: 'copyNewer',
      row: { passwordSet: 1 },
      copy: { passwordSet: 2 },
    })
    expect(await after.eval(() => workerModules.store.settle('copyNewer', 'copy', { copies: 'again', replaced: null }))).toEqual(saved(5))
    const { row, files, copies } = await everything(after)
    expect([row, ...files].map(state => state?.passwordSet)).toEqual([2, 2, 2])
    expect(copies.filter(({ names }) => names?.[0] !== 'again')).toEqual([])
  })

  /** Makes one earlier copy impossible to read, and nothing else. */
  function breakCopy(profile: string, names: string[]): void {
    const copy = fileOf(names, SIZE)
    const isIn = (file: string, part: string | Uint8Array) => readFileSync(file).includes(part)
    if (kind === 'LevelDB') {
      const found = database(profile, large).filter(file => isIn(file, copy.subarray(0, 100)) && !isIn(file, 'vaultId'))
      expect(found).toHaveLength(1)
      return remove(found)
    }
    // In the middle of the copy, the number of the next page, at the start of each page of 4 KiB
    const middle = copy.subarray(100_000, 100_100)
    const [file] = database(profile).filter(file => isIn(file, middle))
    const bytes = readFileSync(file!)
    bytes.writeUInt32BE(0x7FFFFFF0, bytes.indexOf(middle) & ~4095)
    writeFileSync(file!, bytes)
  }

  it('has the other earlier copies if one cannot be read, and none stays with the old password', async () => {
    const { browser, profile } = await startDamaged(() => {})
    const { worker } = await openPage(browser)
    await add(worker, 'fourth', { before: 'import' })
    await browser.close()
    breakCopy(profile, ['first', 'second'])

    const { worker: after } = await openPage(await start(kind, { profile }))
    const { copies } = await everything(after).catch(async () => {
      // SQLite closes the database at the first try, which says nothing about the other copies.
      expect(kind).toBe('SQLite')
      expect(await after.eval(() => workerModules.store.open())).toBe('open')
      return await everything(after)
    })
    expect(copies).toEqual([
      {
        names: ['first'],
        before: null,
      },
      { names: null, before: null },
      {
        names: ['first', 'second', 'third'],
        before: 'import',
      },
    ])
    expect(await add(after, 'fifth', { password: true, copies: 'again', replaced: null })).toEqual(saved(5))
    expect((await everything(after)).copies).toEqual([
      {
        names: ['again'],
        before: null,
      },
      {
        names: ['again'],
        before: 'import',
      },
    ])
  })

  // A database that does not open

  const newPlace = kind === 'SQLite'
    ? { type: 'default' as const, name: 'y3p-2' }
    : { type: 'bucket' as const, name: 'y3p' }
  const FIRST = { type: 'default', name: 'y3p' }
  const replace = (worker: Context, told: Loss[] = []) => worker.eval(told => workerModules.store.replace(told), told)
  const databases = (worker: Context) => worker.eval(() => workerModules.store.databases())
  const stateOf = (worker: Context) => worker.eval(() => workerModules.store.state())

  /** Until the user has the button, in the second run of Chrome. `prepare`: before the damage. */
  async function failTwice(prepare?: (worker: Context) => Promise<unknown>) {
    const { browser: first, profile } = await startDamaged(() => {})
    const { worker: before } = await openPage(first)
    await before.eval(() => workerModules.store.putDraft('form'))
    await prepare?.(before)
    const whole = await everything(before)
    await first.close()
    const putBack = breakDatabase(kind, profile)

    const second = await start(kind, { profile })
    const { worker } = await openPage(second, { opens: false })
    expect(await worker.eval(() => workerModules.store.open())).toBe('CannotOpen')
    expect(await worker.eval(() => workerModules.store.stopTrying())).toBe('restart')
    // Nothing makes a new one in this run of Chrome.
    expect(await worker.eval(() => workerModules.store.stopTrying())).toBe('restart')
    expect(await replace(worker)).toBe('CannotOpen')
    expect(await stateOf(worker)).toEqual({
      place: FIRST,
      hasOld: false,
      hasFailed: true,
      stopped: 'restart',
    })
    await second.close()
    return { profile, putBack, whole }
  }

  /** A page in the next run of Chrome, for which the database still does not open. */
  async function stillFails(profile: string) {
    const browser = await start(kind, { profile })
    const { worker } = await openPage(browser, { opens: false })
    expect(await worker.eval(() => workerModules.store.open())).toBe('CannotOpen')
    expect(await worker.eval(() => workerModules.store.stopTrying())).toBe('replace')
    return { browser, worker }
  }

  it('has everything if the database opens after a new start of Chrome', async () => {
    const { profile, putBack, whole } = await failTwice()
    putBack()
    const { worker } = await openPage(await start(kind, { profile }))
    expect(await everything(worker)).toEqual(whole)
    expect(whole.drafts).toEqual(['form'])
    expect(await begin(worker)).toEqual(saved(3))
    // The next failure is a first one again.
    expect((await stateOf(worker)).hasFailed).toBe(false)
    expect(await worker.eval(() => workerModules.store.stopTrying())).toBe('restart')
  })

  it('makes a new one from the second copies if it still fails, and only then', async () => {
    const { profile, whole } = await failTwice()
    const { browser, worker } = await stillFails(profile)
    expect(await replace(worker)).toEqual(newPlace)
    expect(await everything(worker)).toEqual({ ...whole, copies: [], drafts: [] })
    expect((await look(worker)).verdict).toBe('fine')
    expect(await stateOf(worker)).toMatchObject({ place: newPlace, hasFailed: false, stopped: null })
    expect(await add(worker, 'fourth')).toEqual(saved(4))
    await browser.close()

    const { worker: after } = await openPage(await start(kind, { profile }))
    expect((await look(after)).row!.names).toEqual(['first', 'second', 'third', 'fourth'])
  })

  it('keeps the old one if that opens after all when the user presses the button', async () => {
    const { profile, putBack, whole } = await failTwice()
    putBack()
    const { worker } = await openPage(await start(kind, { profile }), { opens: false })
    expect(await worker.eval(() => workerModules.store.stopTrying())).toBe('replace')
    expect(await replace(worker)).toEqual(FIRST)
    expect(await everything(worker)).toEqual(whole)
    expect(await stateOf(worker)).toMatchObject({ hasOld: false, hasFailed: false, stopped: null })
  })

  it('is made once by two pages at the same time, and by one that comes late', async () => {
    const { profile } = await failTwice()
    const { browser, worker } = await stillFails(profile)
    const { worker: other } = await openPage(browser, { opens: false })
    const { worker: late } = await openPage(browser, { opens: false })
    expect(await Promise.all([
      replace(worker),
      replace(other),
    ])).toEqual([newPlace, newPlace])
    await worker.eval(() => {
      FileSystemFileHandle.prototype.createSyncAccessHandle = async () => {
        throw new DOMException('No space', 'QuotaExceededError')
      }
    })
    expect(await add(worker, 'without a copy')).toEqual(saved(4, { secondCopy: 'failed' }))
    expect(await replace(late)).toEqual(newPlace)
    expect(await add(other, 'other')).toEqual(saved(5))
    expect((await look(late)).row!.names).toEqual([
      'first',
      'second',
      'third',
      'without a copy',
      'other',
    ])
  })

  it('has a save that a page with an open database makes at the same time', async () => {
    const { browser } = await startDamaged(() => {})
    const { worker } = await openPage(browser)
    const { worker: other } = await openPage(browser, { opens: false })
    // Only this page can't open it.
    await other.eval((isShared) => {
      const { open } = IDBFactory.prototype
      IDBFactory.prototype.open = function (...args) {
        if (this === indexedDB && (isShared || args[0] === 'y3p'))
          throw new DOMException('Invented', 'UnknownError')
        return open.apply(this, args)
      }
    }, kind === 'LevelDB')
    expect(await other.eval(() => workerModules.store.stopTrying(true))).toBe('replace')
    await other.eval(() => workerModules.store.stop('before the new place is saved'))
    const replacing = replace(other)
    await expect.poll(() => other.eval(() => workerModules.store.steps()), { timeout: 15_000 }).toHaveLength(1)
    // It waits for the lock of the vault, and goes into the old database, but also into the second copy.
    const adding = add(worker, 'late')
    await other.eval(() => workerModules.store.goOn())
    expect(await replacing).toEqual(newPlace)
    const result = await adding
    const { verdict, row, copy } = await look(other)
    if (typeof result === 'string') {
      // The old one was deleted already.
      expect(verdict).toBe('fine')
    }
    else {
      // Never lost in silence: the user is asked.
      expect(verdict).toBe('copyNewer')
      expect(row!.names).toEqual(['first', 'second', 'third'])
      expect(copy!.names).toEqual(['first', 'second', 'third', 'late'])
    }
  })

  it.each([
    'before the new place is saved',
    'after the new place is saved',
  ])('loses nothing if Chrome is killed %s', async (step) => {
    const { profile, putBack, whole } = await failTwice()
    const { browser, worker } = await stillFails(profile)
    await worker.eval(step => workerModules.store.stop(step), step)
    void replace(worker).catch(() => {})
    await expect.poll(() => worker.eval(() => workerModules.store.steps().at(-1)), { timeout: 15_000 }).toBe(step)
    // What `chrome.storage` was given goes to the disk after a moment.
    await new Promise(resolve => setTimeout(resolve, 500))
    await browser.kill()

    if (step.startsWith('after')) {
      const { worker } = await openPage(await start(kind, { profile }))
      expect(await stateOf(worker)).toMatchObject({ place: newPlace, stopped: null })
      expect(await everything(worker)).toEqual({ ...whole, copies: [], drafts: [] })
      return
    }
    const { browser: next, worker: again } = await stillFails(profile)
    // The one that was not made to the end is deleted at once, unless the damaged one keeps Chrome from it.
    expect(await stateOf(again)).toMatchObject({ place: FIRST, hasOld: kind === 'LevelDB' })
    await next.close()
    // And if the old one opens now, that is it, and nothing of the other one stays.
    putBack()
    const { worker: last } = await openPage(await start(kind, { profile }))
    expect(await everything(last)).toEqual(whole)
    await expect.poll(() => databases(last)).toEqual(['default y3p'])
    expect((await stateOf(last)).hasOld).toBe(false)
  })

  it('overwrites what an earlier try has left', async () => {
    const { profile } = await failTwice()
    const { worker } = await stillFails(profile)
    // As if Chrome could not delete it
    await worker.eval(async (place) => {
      const factory = place.type === 'bucket'
        ? (await navigator.storageBuckets.open(place.name, { persisted: true, durability: 'strict' })).indexedDB
        : indexedDB
      const db = await new Promise<IDBDatabase>((resolve) => {
        const request = factory.open(place.name, 1)
        request.onupgradeneeded = () => ['vaults', 'copies', 'drafts'].forEach(store => request.result.createObjectStore(store))
        request.onsuccess = () => resolve(request.result)
      })
      const transaction = db.transaction(['vaults', 'drafts'], 'readwrite')
      transaction.objectStore('vaults').put(new Uint8Array(100), 7)
      transaction.objectStore('drafts').put({ id: 'old' }, [1, 'old'])
      await new Promise(resolve => transaction.oncomplete = resolve)
      db.close()
    }, newPlace)
    expect(await replace(worker)).toEqual(newPlace)
    expect(await worker.eval(() => workerModules.store.numbers())).toEqual([1])
    expect((await everything(worker)).drafts).toEqual([])
  })

  it('makes no new one before the user knows of each vault what is lost', async () => {
    const { profile } = await failTwice(async (worker) => {
      await worker.eval(() => workerModules.store.create('without a copy'))
      await worker.eval(async () => {
        const folder = await navigator.storage.getDirectory()
        for (const file of ['vault-2.a', 'vault-2.b'])
          await folder.removeEntry(file).catch(() => {})
      })
      await add(worker, 'fourth', {
        oldAccess: { password: 'an earlier copy' },
      })
      await worker.eval(() => workerModules.store.expectMore(1))
    })
    const { worker } = await stillFails(profile)
    const losses: Loss[] = [
      { type: 'lacksLast', number: 1 },
      { type: 'oldAccess', number: 1 },
      { type: 'notShown', number: 2 },
    ]
    for (const loss of losses)
      expect(await replace(worker, losses.filter(other => other !== loss))).toBe('Changed')
    expect(await stateOf(worker)).toMatchObject({ place: FIRST, hasOld: false, stopped: 'replace' })
    expect(await replace(worker, losses)).toEqual(newPlace)
    // The app still says it, and does not take one for a vault that was never there.
    expect((await look(worker)).verdict).toBe('olderThanMark')
    expect((await look(worker, 2)).verdict).toBe('missing')
  })

  it('does not take a database that only fails for a while for a damaged one', async () => {
    const { browser } = await startDamaged(() => {})
    const { worker } = await openPage(browser, { opens: false })
    await worker.eval(() => workerModules.store.stopTrying(true))
    await worker.eval(() => {
      const { prototype } = IDBFactory
      const { open } = prototype
      let left = 6
      prototype.open = function (...args) {
        if (left-- > 0)
          throw new DOMException('Invented', 'AbortError')
        return open.apply(this, args)
      }
    })
    // Three tries each.
    expect(await worker.eval(() => workerModules.store.open())).toBe('Busy')
    expect(await replace(worker)).toBe('Busy')
    expect(await replace(worker)).toEqual(FIRST)
    expect((await look(worker)).verdict).toBe('fine')
  })

  it('leaves a database of a newer version as it is', async () => {
    const { browser } = await startDamaged(() => {})
    const { worker } = await openPage(browser)
    await worker.eval(() => new Promise<void>((resolve) => {
      const request = indexedDB.open('y3p', 2)
      request.onupgradeneeded = () => request.transaction!.objectStore('vaults').put('newer', 5)
      request.onsuccess = () => {
        request.result.close()
        resolve()
      }
    }))
    expect(await worker.eval(() => workerModules.store.open())).toBe('NewerDatabase')
    await worker.eval(() => workerModules.store.stopTrying(true))
    expect(await replace(worker)).toBe('NewerDatabase')
    expect(await databases(worker)).toEqual(['default y3p'])
    expect(await worker.eval(() => new Promise((resolve) => {
      const request = indexedDB.open('y3p')
      request.onsuccess = () => {
        const keys = request.result.transaction('vaults').objectStore('vaults').getAllKeys()
        keys.onsuccess = () => {
          resolve([request.result.version, keys.result])
          request.result.close()
        }
      }
    }))).toEqual([
      2,
      [1, 5],
    ])
  })

  it('says that a copy with the old password is left as long as the old database is there', async () => {
    const { profile } = await failTwice()
    const old = database(profile, kind === 'SQLite'
      ? /./
      : /^CURRENT$|\.log$|\.ldb$/)
    const { browser, worker } = await stillFails(profile)
    // Another page has it open, or Chrome can't delete it.
    await worker.eval(() => {
      IDBFactory.prototype.deleteDatabase = () => {
        throw new DOMException('Invented', 'UnknownError')
      }
    })
    await replace(worker)
    expect(await add(worker, 'fourth', { password: true })).toEqual(saved(4, { oldCopyLeft: true }))
    expect(await add(worker, 'fifth')).toEqual(saved(5, { oldCopyLeft: true }))
    await browser.close()

    // Chrome could delete it now.
    old.filter(file => existsSync(file)).forEach(file => rmSync(file))
    const { worker: after } = await openPage(await start(kind, { profile }))
    expect(await begin(after)).toEqual(saved(5))
    expect((await stateOf(after)).hasOld).toBe(false)
  })

  it('finds the vault missing if the storage bucket is gone, and takes the second copy', async () => {
    const { browser, profile } = await startDamaged(() => {})
    const { worker } = await openPage(browser, { opens: false })
    const bucket = { type: 'bucket' as const, name: 'y3p' }
    expect(await worker.eval(place => workerModules.store.open(place), bucket)).toBe('open')
    expect((await look(worker)).verdict).toBe('missing')
    await worker.eval(() => workerModules.store.settle('missing', 'copy'))
    expect(await add(worker, 'in the bucket')).toEqual(saved(5))
    await browser.close()
    spoil(filesIn(profile, 'WebStorage', /^QuotaManager/))

    const { worker: after } = await openPage(await start(kind, { profile }), { opens: false })
    expect(await after.eval(place => workerModules.store.open(place), bucket)).toBe('open')
    expect((await look(after)).verdict).toBe('missing')
    expect(await after.eval(() => workerModules.store.settle('missing', 'copy'))).toEqual(saved(6))
    expect((await look(after)).row!.names).toContain('in the bucket')
    expect(await add(after, 'more')).toEqual(saved(7))
  })
})
