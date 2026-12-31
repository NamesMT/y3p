import type { Browser, Page } from '@local/browser-tests'
import type { OwnServer } from '@local/sync-lab/services'
import type { AddressInfo } from 'node:net'
import { createServer, request } from 'node:http'
import { launch } from '@local/browser-tests'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { add, changePassword, codeOf, create, lock, names, openApp, openPopup, PASSWORD, unlock } from './vault-help'

// Two computers with one vault, in the test build, against our real server.

const HOST = 'http://127.0.0.1/*'

let server: OwnServer
let first: Browser
let second: Browser
let laptop: Page
let desktop: Page
let home: number
let joined: number

beforeAll(async () => {
  server = await startServer();
  [first, second] = await Promise.all([1, 2].map(() => launch({
    extension: 'test',
    chrome: 'current',
    hosts: [HOST],
  }))) as [Browser, Browser]
}, 600_000)
afterAll(async () => {
  await Promise.all([
    first?.close(),
    second?.close(),
    server?.stop(),
  ])
})

/** Without the last result: it can have numbers that JSON does not know. */
function lineOf(page: Page, number: number) {
  return page.eval((number) => {
    const line = vaults.sync(number).value
    return line && { ...line, result: null }
  }, number)
}
async function isSynced(page: Page, number: number): Promise<void> {
  await expect.poll(async () => (await lineOf(page, number))?.state, { timeout: 10_000 }).toEqual({ type: 'synced' })
}

it('connects a vault', async () => {
  laptop = await openApp(first)
  home = await create(laptop, 'Home')
  await add(laptop, home, 'GitHub')
  expect(await lineOf(laptop, home)).toBe(null)
  const invite = await server.invite()
  expect(await laptop.eval((number, address, invite, password) => vaults.connect(number, {
    type: 'server',
    address,
    invite,
  }, 'first', {
    password: modules.toUtf8(password),
  }), home, server.address, invite, PASSWORD)).toMatchObject({ type: 'synced', isUploaded: true })
  await isSynced(laptop, home)
  expect(await lineOf(laptop, home)).toMatchObject({ type: 'server', address: server.address, newPassword: false })
})

it('takes back only a try that did not work', async () => {
  const before = await lineOf(laptop, home)
  await laptop.eval(number => vaults.giveUp(number, 'first'), home)
  // Another page tries another server.
  expect(await codeOf(laptop.eval((number, password) => vaults.connect(number, {
    type: 'server',
    address: 'http://127.0.0.1:9',
    invite: 'invented',
  }, 'second', {
    password: modules.toUtf8(password),
  }), home, PASSWORD))).toBe('Changed')
  await laptop.eval(number => vaults.giveUp(number, 'second'), home)
  expect(await lineOf(laptop, home)).toMatchObject({ id: before!.id })
})

it('joins on another computer', async () => {
  desktop = await openApp(second)
  const made = await laptop.eval((number, password) => vaults.pairing(number, {
    password: modules.toUtf8(password),
  }), home, PASSWORD)
  if (made.type !== 'code')
    throw new Error(made.type)
  // Its timer stands still while the computer sleeps.
  expect(await codeOf(desktop.eval(async (code, password, master) => {
    const joining = await vaults.prepareJoin({
      type: 'pairing',
      code: modules.toUtf8(code),
      password: modules.toUtf8(password),
    })
    const { now } = Date
    Date.now = () => now() + 5 * 60_000 + 1000
    try {
      return await joining.join({
        password: modules.toUtf8(master),
      }, 'Desktop')
    }
    finally {
      Date.now = now
    }
  }, made.code, made.password, PASSWORD))).toBe('NotOpen')
  const result = await desktop.eval(async (code, password, master) => {
    const joining = await vaults.prepareJoin({
      type: 'pairing',
      code: modules.toUtf8(code),
      password: modules.toUtf8(password),
    })
    const wrong = await joining.join({
      password: modules.toUtf8('not the password'),
    }, 'Desktop').catch(error => error.code)
    return {
      here: joining.here,
      address: joining.address,
      wrong,
      joined: await joining.join({
        password: modules.toUtf8(master),
      }, 'Desktop'),
    }
  }, made.code, made.password, PASSWORD)
  expect(result).toMatchObject({
    here: null,
    address: server.address,
    wrong: 'WrongCredential',
    joined: { type: 'joined', reports: [] },
  })
  joined = (result.joined as { number: number }).number
  expect(await names(desktop, joined)).toEqual(['GitHub'])
  await isSynced(desktop, joined)
})

it('shows an edit on the other computer by itself, in both directions', async () => {
  await add(laptop, home, 'From the laptop')
  await expect.poll(() => names(desktop, joined), { timeout: 10_000 }).toEqual(['From the laptop', 'GitHub'])
  await add(desktop, joined, 'From the desktop')
  await expect.poll(() => names(laptop, home), { timeout: 10_000 }).toEqual(['From the desktop', 'From the laptop', 'GitHub'])
  await isSynced(laptop, home)
  await isSynced(desktop, joined)
})

it('syncs what both changed while the server was away', async () => {
  await server.kill()
  await add(laptop, home, 'Offline on the laptop')
  await add(desktop, joined, 'Offline on the desktop')
  await expect.poll(async () => (await lineOf(laptop, home))?.state, { timeout: 10_000 }).toMatchObject({ type: 'offline', why: 'unreachable' })
  await expect.poll(async () => (await lineOf(desktop, joined))?.state, { timeout: 10_000 }).toMatchObject({ type: 'offline', why: 'unreachable' })
  await server.start()
  for (const [page, number] of [
    [laptop, home],
    [desktop, joined],
  ] as const)
    expect(await page.eval(number => vaults.syncNow(number), number)).toMatchObject({ type: 'synced' })
  await expect.poll(() => names(laptop, home), { timeout: 10_000 }).toHaveLength(5)
  await expect.poll(() => names(desktop, joined), { timeout: 10_000 }).toHaveLength(5)
  // Chrome itself writes down each request that failed.
  for (const page of [laptop, desktop])
    expect((await page.violations()).filter(text => !text.includes('net::ERR_CONNECTION'))).toEqual([])
})

it('stops when the vault locks, and goes on when it opens', async () => {
  await lock(desktop, joined)
  await add(laptop, home, 'While it was locked')
  await isSynced(laptop, home)
  await unlock(desktop, joined)
  await expect.poll(() => names(desktop, joined), { timeout: 10_000 }).toHaveLength(6)
})

it('opens with the old password until the user has shown the new one', async () => {
  const confirm = (password: string) => codeOf(desktop.eval((number, password) => vaults.run(number, 'confirmAccess', {
    password: modules.toUtf8(password),
  }), joined, password))
  await changePassword(laptop, home, 'changed on the laptop')
  await expect.poll(async () => (await lineOf(desktop, joined))?.newPassword, { timeout: 10_000 }).toBe(true)
  await lock(desktop, joined)
  expect(await unlock(desktop, joined, 'neither of them')).toMatchObject({ type: 'wrong' })
  expect(await unlock(desktop, joined)).toEqual({ type: 'open' })
  // Nothing that is done meanwhile takes the old one away.
  await add(desktop, joined, 'Opened with the old one')
  expect(await codeOf(desktop.eval(number => vaults.run(number, 'eraseEntries', [], true), joined))).toBe('ConfirmAccess')
  const makeKit = (kind: 'normal' | 'strict') => codeOf(desktop.eval(async (number, password, kind) => (await vaults.run(number, 'newKit', {
    password: modules.toUtf8(password),
  }, kind)).kit.kind, joined, PASSWORD, kind))
  // A strict kit is worth nothing to somebody who does not know the new password: they are told.
  expect(await makeKit('strict')).toBe('ConfirmAccess')
  expect(await makeKit('normal')).toBe('normal')
  await lock(desktop, joined)
  expect(await unlock(desktop, joined)).toEqual({ type: 'open' })

  expect(await confirm(PASSWORD)).toBe('WrongCredential')
  expect(await confirm('changed on the laptop')).toBe(0)
  expect((await lineOf(desktop, joined))?.newPassword).toBe(false)
  await lock(desktop, joined)
  expect(await unlock(desktop, joined)).toMatchObject({ type: 'wrong' })
  expect(await unlock(desktop, joined, 'changed on the laptop')).toEqual({ type: 'open' })

  // Unlocking with the new one shows it too.
  await changePassword(laptop, home, 'changed again', 'changed on the laptop')
  await expect.poll(async () => (await lineOf(desktop, joined))?.newPassword, { timeout: 10_000 }).toBe(true)
  await lock(desktop, joined)
  expect(await unlock(desktop, joined, 'changed again')).toEqual({ type: 'open' })
  await expect.poll(async () => (await lineOf(desktop, joined))?.newPassword).toBe(false)
  await lock(desktop, joined)
  expect(await unlock(desktop, joined, 'changed on the laptop')).toMatchObject({ type: 'wrong' })
  await unlock(desktop, joined, 'changed again')
})

it('uploads an edit from the popup, which closes at once', async () => {
  // As after a new start of Chrome, which forgets everything of the session, while the server is away.
  const { at } = (await lineOf(laptop, home))!
  expect(at).toBeGreaterThan(0)
  await laptop.eval(number => chrome.storage.session.remove(`sync-${number}`), home)
  await laptop.close()
  await server.kill()
  const popup = await openPopup(first)
  await expect.poll(async () => (await lineOf(popup, home))?.state, { timeout: 10_000 }).toMatchObject({ type: 'offline' })
  expect((await lineOf(popup, home))?.at).toBe(at)
  await server.start()
  // The other computer has seen it too, and would wait longer and longer.
  for (const [page, number] of [
    [popup, home],
    [desktop, joined],
  ] as const)
    await page.eval(number => vaults.syncNow(number), number)
  await isSynced(popup, home)
  // Every state from now on
  await popup.eval((number) => {
    const states: string[] = []
    Object.assign(globalThis, { states })
    chrome.storage.session.onChanged.addListener(({ [`sync-${number}`]: change }) => {
      states.push((change?.newValue as { state: { type: string } } | undefined)?.state.type ?? '')
      if (states.at(-1) === 'uploading')
        window.close()
    })
  }, home)
  await add(popup, home, 'From the popup')
  await popup.closed()
  await expect.poll(() => names(desktop, joined), { timeout: 10_000 }).toContain('From the popup')
  // The next page finds out what came of it.
  laptop = await openApp(first)
  await isSynced(laptop, home)
})

it('says that Chrome does not let it reach the server any more', async () => {
  expect(await desktop.eval(address => modules.hasPermission(address), server.address)).toBe(true)
  await desktop.eval(() => modules.keepPermissions([]))
  await add(desktop, joined, 'Without permission')
  await expect.poll(async () => (await lineOf(desktop, joined))?.state, { timeout: 10_000 }).toEqual({ type: 'paused', why: 'permission' })
  // Its last request can still fail after this.
  await desktop.close()
  expect((await desktop.violations()).filter(text => !text.includes('CORS') && !text.includes('net::ERR_FAILED'))).toEqual([])
})

it('goes on after answers that got lost', async () => {
  let isLost = (_method: string, _path: string) => false
  const between = createServer((asked, answer) => {
    asked.pipe(request(server.address + asked.url, { method: asked.method, headers: asked.headers }, (given) => {
      if (isLost(asked.method!, asked.url!))
        given.resume().on('end', () => answer.destroy())
      else
        given.pipe(answer.writeHead(given.statusCode!, given.headers))
    }))
  })
  await new Promise<void>(resolve => between.listen(0, '127.0.0.1', resolve))
  try {
    const { port } = between.address() as AddressInfo
    const number = await create(laptop, 'Lost')
    const connect = async (invite: string) => laptop.eval((number, address, invite, password) => vaults.connect(number, {
      type: 'server',
      address,
      invite,
    }, 'third', {
      password: modules.toUtf8(password),
    }), number, `http://127.0.0.1:${port}`, invite, PASSWORD)
    const invite = await server.invite()
    // It is uploaded, and only reading it back fails.
    let isUploaded = false
    isLost = (method, path) => {
      isUploaded ||= method === 'PUT'
      return isUploaded && method === 'GET' && path.includes('/files/')
    }
    expect(await connect(invite)).toMatchObject({ type: 'failed' })
    expect(isUploaded).toBe(true)
    // The invite is used up, so the login stays.
    await laptop.eval(number => vaults.giveUp(number, 'third'), number)
    expect(await lineOf(laptop, number)).not.toBe(null)
    isLost = () => false
    expect(await connect(invite)).toMatchObject({ type: 'synced', isUploaded: true })

    isLost = (method, path) => method === 'DELETE' && !path.includes('/devices')
    const stop = () => laptop.eval((number, password) => vaults.stopEverywhere(number, true, {
      password: modules.toUtf8(password),
    }), number, PASSWORD)
    expect(await stop()).toMatchObject({ type: 'failed' })
    isLost = () => false
    expect(await stop()).toEqual({ type: 'stoppedAll', left: 0 })
    expect(await lineOf(laptop, number)).toBe(null)
  }
  finally {
    between.closeAllConnections()
    between.close()
  }
})
