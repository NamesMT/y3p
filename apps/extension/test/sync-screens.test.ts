import type { Browser, Page } from '@local/browser-tests'
import type { OwnServer } from '@local/sync-lab/services'
import type { Proxy } from './proxy'
import { launch } from '@local/browser-tests'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { closePopup, confirm, exportTo, fill, goToSettings, hasTitle, isOwner, nav, openPopup, placeOf, press, readKit, setPassword, shows, text, unlockWith } from './daily-help'
import { startProxy } from './proxy'
import { profileFolder } from './store-help'
import { add, changePassword, create, openApp, PASSWORD } from './vault-help'

// Sync as two people see it at two computers: only by what stands on the pages, against our real server.

const HOST = 'http://127.0.0.1/*'
const CHANGED = 'changed on the laptop'

let server: OwnServer
/** To where the vault moves */
let other: OwnServer
let first: Browser
let second: Browser
let third: Browser | undefined
/** Of the browsers with the shipped build */
let proxy: Proxy
/** Of the tests, for edits that no screen is needed for */
let app: Page
let laptop: Page
let desktop: Page
let tablet: Page
let kitCode: string

beforeAll(async () => {
  // Nobody clicks as fast as these tests.
  [server, other] = [await startServer({ requests: 5000 }), await startServer()]
  proxy = await startProxy(server.address);
  [first, second] = await Promise.all((['test', 'shipped'] as const).map(extension => launch({
    extension,
    chrome: 'current',
    hosts: [HOST],
    args: extension === 'shipped'
      ? proxy.args
      : [],
  }))) as [Browser, Browser]
  app = await openApp(first)
  await create(app, 'Home')
  await add(app, 1, 'GitHub')
  // Nobody can answer Chrome here if y3p gives the host back after a try, and asks for it again.
  await app.eval(() => void navigator.locks.request('permissions', { mode: 'shared' }, () => new Promise(() => {})))
  laptop = await first.page('vault.html#1')
}, 600_000)
afterAll(async () => {
  await Promise.all([
    first?.close(),
    second?.close(),
    third?.close(),
    server?.stop(),
    other?.stop(),
  ])
  proxy?.stop()
})

/** What a person takes from the page to the other computer */
async function pairingOn(page: Page): Promise<{ code: string, password: string }> {
  await hasTitle(page, 'Add a device')
  await shows(page, 'Type the pairing password there')
  return await page.eval(() => ({
    code: document.querySelector('textarea')!.value,
    password: document.querySelector('main ol li:nth-child(2) p')!.textContent.trim(),
  }))
}

/** To the page with the address and the invite */
async function toServer(page: Page): Promise<void> {
  await press(page, 'Set up sync')
  await isOwner(page)
  await hasTitle(page, 'Sync this vault')
  await press(page, 'Continue')
  await hasTitle(page, 'Connect a y3p server')
}

it('keeps nothing of a try that the user gave up', async () => {
  await shows(laptop, 'GitHub')
  await goToSettings(laptop, 'Sync')
  await shows(laptop, 'Home is only on this device.')
  await toServer(laptop)
  await press(laptop, 'Connect')
  await shows(laptop, 'Type the address.')
  await fill(laptop, 'Address of the server', 'http://192.168.0.1')
  await fill(laptop, 'Invite', 'invented')
  await press(laptop, 'Connect')
  await shows(laptop, 'Only this device itself can have one with http://.')
  await fill(laptop, 'Address of the server', server.address)
  await press(laptop, 'Connect')
  await shows(laptop, 'This code doesn’t work')
  // Nobody listens there.
  await fill(laptop, 'Invite', 'invented'.padEnd(43, 'x'))
  await fill(laptop, 'Address of the server', 'http://127.0.0.1:9')
  await press(laptop, 'Connect')
  await shows(laptop, 'Nobody answers at this address')
  await press(laptop, 'Back')
  await press(laptop, 'Cancel')
  await shows(laptop, 'Home is only on this device.')
})

it('connects after the address was corrected', async () => {
  await toServer(laptop)
  await fill(laptop, 'Address of the server', 'http://127.0.0.1:9')
  await fill(laptop, 'Invite', await server.invite())
  await press(laptop, 'Connect')
  await shows(laptop, 'Nobody answers at this address')
  await fill(laptop, 'Address of the server', server.address)
  await press(laptop, 'Connect')
  await hasTitle(laptop, 'Connected')
  await shows(laptop, 'Sync is not a backup')
})

it('joins on another computer', async () => {
  await press(laptop, 'Add another device')
  const { code, password } = await pairingOn(laptop)
  expect(code).toMatch(/^y3p-pair:/)

  desktop = await second.page('vault.html')
  await press(desktop, 'Join a synced vault')
  await hasTitle(desktop, 'Join a synced vault')
  await fill(desktop, 'Pairing code', code)
  await fill(desktop, 'Pairing password', '0000000000')
  await press(desktop, 'Continue')
  await shows(desktop, 'This password doesn’t open this code.')
  await fill(desktop, 'Pairing password', password)
  await press(desktop, 'Continue')
  await hasTitle(desktop, 'Joining this vault')
  await shows(desktop, server.address)
  // When the computer is locked, nothing that was typed stays.
  await fill(desktop, 'Master password', PASSWORD)
  await desktop.eval(() => new BroadcastChannel('y3p').postMessage({ computer: 'locked' }))
  await shows(desktop, 'This took too long')
  expect(await desktop.eval(() => Array.from(document.querySelectorAll<HTMLInputElement>('main input:not([type=file]), main textarea'), ({ value }) => value).join(''))).toBe('')
  await fill(desktop, 'Pairing code', code)
  await fill(desktop, 'Pairing password', password)
  await press(desktop, 'Continue')
  await hasTitle(desktop, 'Joining this vault')
  await fill(desktop, 'Master password', 'not the password')
  await press(desktop, 'Join')
  await shows(desktop, 'This is not the master password of the vault.')
  await fill(desktop, 'Master password', PASSWORD)
  await press(desktop, 'Join')
  await shows(desktop, 'GitHub')
  await shows(desktop, 'Synced')
  await press(laptop, 'Done')
  await shows(laptop, server.address)
})

it('says on both computers that they have the same name, until one has another', async () => {
  // As after a copy of the browser profile
  await app.eval(() => vaults.run(1, 'renameDevice', 'Computer'))
  await goToSettings(desktop, 'Sync')
  await press(desktop, 'Rename this device')
  await fill(desktop, 'Device name', 'Computer')
  await press(desktop, 'Save')
  await nav(desktop, 'Codes')
  for (const page of [desktop, laptop])
    await shows(page, 'Another device is also called Computer.')
  const popup = await openPopup(second, desktop)
  await shows(popup, 'Another device is also called Computer.')
  await closePopup(popup)
  await press(desktop, 'Rename or look')
  await press(desktop, 'Rename this device')
  await fill(desktop, 'Device name', 'Desktop')
  await press(desktop, 'Save')
  for (const page of [desktop, laptop])
    await expect.poll(() => text(page), { timeout: 30_000 }).not.toContain('Another device is also called')
  await nav(desktop, 'Codes')
})

it('shows what the other computer added, and how sync goes', async () => {
  await add(app, 1, 'From the laptop')
  await shows(desktop, 'From the laptop')
  const popup = await openPopup(second, desktop)
  await shows(popup, 'Synced')
  await closePopup(popup)
})

it('counts the synced copy once the saved kit opens it', async () => {
  await shows(laptop, 'Not backed up')
  const newKit = (kind: 'normal' | 'strict') => app.eval(async (kind, password) => {
    const { kit } = await vaults.run(1, 'newKit', {
      password: modules.toUtf8(password),
    }, kind)
    await vaults.run(1, 'confirmKit', kit.id)
    return kit.code
  }, kind, PASSWORD)
  await newKit('normal')
  await shows(laptop, 'Your kit opens the synced copy')
  // The user of the other computer has not shown that they have this kit.
  await shows(desktop, 'There is another recovery kit now')
  await shows(desktop, 'Not backed up')
  kitCode = await newKit('strict')
  await shows(laptop, 'Your kit opens the synced copy')
})

it('says what sync found until the user has read it', async () => {
  // As if the storage had lost something. A round that still runs has another state, and can write over it.
  await expect.poll(async () => {
    await app.eval(async () => {
      const { 'sync-1': line } = await chrome.storage.session.get<Record<string, { state: { type: string } }>>('sync-1')
      if (line?.state.type === 'synced') {
        await chrome.storage.session.set({
          'sync-1': {
            ...line,
            notes: [
              { type: 'older', id: '00' },
            ],
          },
        })
      }
    })
    return await text(laptop)
  }, { timeout: 15_000, interval: 500 }).toContain('Synced, but look at this')
  await press(laptop, 'Synced, but look at this')
  await shows(laptop, 'The storage gave an older file')
  await press(laptop, 'Got it: The storage gave an older file')
  await expect.poll(() => text(laptop)).not.toContain('older file')
  await shows(laptop, 'Synced')
})

it('asks for a master password that was changed elsewhere', async () => {
  await changePassword(app, 1, CHANGED)
  await shows(desktop, 'The master password was changed on another device')
  const popup = await openPopup(second, desktop)
  await press(popup, 'Confirm the new master password')
  const opened = await second.opened('vault.html')
  await shows(opened, 'It was changed, and you have not shown yet that you have the new one.')
  expect(await placeOf(opened)).toBe('#1')
  await opened.close()

  await press(desktop, 'Continue')
  await hasTitle(desktop, 'Do you know the new master password?')
  await fill(desktop, 'New master password', PASSWORD)
  await press(desktop, 'Confirm')
  await shows(desktop, 'It doesn’t open the vault.')
  await fill(desktop, 'New master password', CHANGED)
  await press(desktop, 'Confirm')
  // Both have changed.
  await hasTitle(desktop, 'Do you have the new recovery kit?')
  await fill(desktop, 'Kit code', kitCode)
  await press(desktop, 'Confirm')
  await shows(desktop, 'Type the master password.')
  await fill(desktop, 'Master password', CHANGED)
  await press(desktop, 'Confirm')
  await shows(desktop, 'GitHub')
  await expect.poll(() => text(desktop)).not.toContain('Show that you have the new one')
  await press(desktop, 'Lock Home')
  await unlockWith(desktop, CHANGED)
  await shows(desktop, 'GitHub')
})

it('joins with a strict kit, which needs the password too', async () => {
  await press(laptop, 'Add a device')
  await isOwner(laptop, CHANGED)
  const { code, password } = await pairingOn(laptop)
  await press(laptop, 'Done')
  third = await launch({
    extension: 'shipped',
    chrome: 'current',
    hosts: [HOST],
    args: proxy.args,
  })
  tablet = await third.page('vault.html')
  const page = tablet
  await press(page, 'Join a synced vault')
  await fill(page, 'Pairing code', code)
  await fill(page, 'Pairing password', password)
  await press(page, 'Continue')
  await press(page, 'Use the recovery kit instead')
  await fill(page, 'Kit code', kitCode)
  await press(page, 'Join')
  await shows(page, 'This is a strict kit.')
  await fill(page, 'Master password', CHANGED)
  await fill(page, 'Name of this device', 'Tablet')
  await press(page, 'Join')
  await shows(page, 'From the laptop')
})

it('removes a device', async () => {
  await add(app, 1, 'Before it goes')
  await shows(tablet, 'Before it goes')
  await press(laptop, 'Devices')
  await hasTitle(laptop, 'Devices')
  await shows(laptop, 'Tablet')
  await press(laptop, 'Remove Tablet')
  await press(laptop, 'It is lost or stolen')
  await press(laptop, 'Remove')
  await shows(laptop, 'Tablet was removed')
  // With the list, which moves the button below it
  await shows(laptop, 'Add a device')
  await press(laptop, 'Done')
  await add(app, 1, 'After it is gone')
  await shows(tablet, 'Sync is paused')
  expect(await text(tablet)).not.toContain('After it is gone')
})

it('lets a device that the server refuses join again, once its vault has made room', async () => {
  await press(tablet, 'Sync is paused')
  await shows(tablet, 'The server refuses this device')
  expect(await text(tablet)).not.toContain('Join as a new device')
  await press(tablet, 'Manage vaults')
  await press(tablet, 'Remove Home')
  await fill(tablet, 'Type Home to confirm', 'Home')
  await press(tablet, 'Move to Removed vaults')
  await press(laptop, 'Add a device')
  await isOwner(laptop, CHANGED)
  const { code, password } = await pairingOn(laptop)
  await press(laptop, 'Done')
  await press(tablet, 'Join a synced vault')
  await fill(tablet, 'Pairing code', code)
  await fill(tablet, 'Pairing password', password)
  await press(tablet, 'Continue')
  await fill(tablet, 'Master password', CHANGED)
  await fill(tablet, 'Name of this device', 'Tablet again')
  await press(tablet, 'Join')
  await shows(tablet, 'After it is gone')
  // What only the old one has can still be brought back.
  await goToSettings(tablet, 'Manage vaults')
  await press(tablet, 'Removed vaults')
  await shows(tablet, 'Compare')

  await press(laptop, 'Devices')
  await press(laptop, 'Remove Tablet again')
  await press(laptop, 'It is lost or stolen')
  await press(laptop, 'Remove')
  await shows(laptop, 'Tablet again was removed')
  // With the list, which moves the button below it
  await shows(laptop, 'Add a device')
  await press(laptop, 'Done')
})

it('moves to another storage, and the other computer follows with a code', async () => {
  const invite = await other.invite()
  await goToSettings(laptop, 'Sync')
  await press(laptop, 'Move or change access')
  await isOwner(laptop, CHANGED)
  await hasTitle(laptop, 'Move or change access')
  await press(laptop, 'Continue')
  await hasTitle(laptop, 'Where to move')
  await press(laptop, 'Continue')
  await fill(laptop, 'Address of the server', other.address)
  await fill(laptop, 'Invite', 'invented')
  await press(laptop, 'Move')
  await shows(laptop, 'This code doesn’t work')
  await fill(laptop, 'Invite', invite)
  await press(laptop, 'Move')
  await hasTitle(laptop, 'Bring your other devices along')
  await shows(laptop, 'Not here yet')

  // It hears of that in the old place, and may not ask the new one before the user has seen the address.
  await goToSettings(desktop, 'Sync')
  await shows(desktop, 'The vault moved to another storage')
  const name = await laptop.eval(() => document.querySelector('main li button')!.getAttribute('aria-label')!)
  await press(laptop, name)
  await shows(laptop, 'Type the password of the code there')
  const { code, password } = await laptop.eval(() => ({
    code: document.querySelector('textarea')!.value,
    password: document.querySelector('main ol li:nth-child(2) p')!.textContent.trim(),
  }))
  expect(code).toMatch(/^y3p-store:/)
  await press(desktop, 'Type the update code')
  await fill(desktop, 'Update code', code)
  await fill(desktop, 'Password of the code', '0000000000')
  await press(desktop, 'Continue')
  await shows(desktop, 'This password doesn’t open this code')
  await fill(desktop, 'Password of the code', password)
  await press(desktop, 'Continue')
  await hasTitle(desktop, 'Follow to the new place')
  await shows(desktop, other.address)
  proxy.open(other.address)
  await press(desktop, 'Go on')
  await shows(desktop, 'State')
  await shows(desktop, other.address)
  await add(app, 1, 'After the move')
  await press(laptop, 'Done')
  await shows(laptop, 'All devices have moved')
  await press(laptop, 'Delete the old files')
  await expect.poll(() => text(laptop), { timeout: 15_000 }).not.toContain('All devices have moved')
  await expect.poll(() => app.eval(() => vaults.sync(1).value)).toMatchObject({ address: other.address, old: null, waiting: [] })
  await expect.poll(() => desktop.eval(() => document.body.textContent)).toContain('Synced')
})

it('stops on this device only, and still asks for a new password', async () => {
  await changePassword(app, 1, PASSWORD, CHANGED)
  await shows(desktop, 'The master password was changed on another device')
  await goToSettings(desktop, 'Sync')
  await press(desktop, 'Stop syncing')
  await hasTitle(desktop, 'Stop syncing')
  await press(desktop, 'Stop syncing')
  await shows(desktop, 'is only on this device.')
  await shows(desktop, 'The master password was changed on another device')
  await press(desktop, 'Continue')
  await fill(desktop, 'New master password', PASSWORD)
  await press(desktop, 'Confirm')
  await expect.poll(() => text(desktop)).not.toContain('The master password was changed')
  await shows(laptop, 'Synced')
})

it('comes back to the guide after new keys from each page that it opens', async () => {
  const guide = () => hasTitle(laptop, 'What is left to do')
  await goToSettings(laptop, 'Backup and recovery')
  await press(laptop, 'Change password')
  await isOwner(laptop)
  await press(laptop, 'Someone may know it')
  await press(laptop, 'Continue')
  await press(laptop, 'Copy everything to a new vault')
  await setPassword(laptop, 'five fresh words for this')
  await press(laptop, 'Create and copy')
  await press(laptop, 'Save a recovery kit')
  await press(laptop, 'Show my kit')
  await confirm(laptop, await readKit(laptop))
  await exportTo(laptop, profileFolder())
  await press(laptop, 'Done')
  await guide()
  await shows(laptop, 'First make sure Home 2 has synced.')

  await press(laptop, 'Manage devices for Home')
  await hasTitle(laptop, 'Devices')
  await shows(laptop, 'Home')
  // The list, which moves the button
  await shows(laptop, ' ID ')
  await press(laptop, 'Done')
  await guide()
  await press(laptop, 'Set up sync')
  await hasTitle(laptop, 'Is it you?')
  await press(laptop, 'Cancel')
  await guide()

  await press(laptop, 'Set up sync')
  await isOwner(laptop, 'five fresh words for this')
  await hasTitle(laptop, 'Sync this vault')
  await shows(laptop, 'The same server as another vault')
  await press(laptop, 'Connect')
  await hasTitle(laptop, 'Connected')
  await press(laptop, 'Done')
  await guide()
  await press(laptop, 'Add a device')
  await isOwner(laptop, 'five fresh words for this')
  await pairingOn(laptop)
  await press(laptop, 'Done')
  await guide()

  // It is about the old vault, and nothing ends before the answer.
  await press(laptop, 'Stop and delete')
  await hasTitle(laptop, 'Stop syncing')
  await press(laptop, 'Cancel')
  await guide()
  // A tick is only on this device, so nothing waits for an upload.
  await press(laptop, 'See the list')
  await press(laptop, 'GitHub')
  await shows(laptop, '1 of')
  await press(laptop, 'Back')
  await guide()
  expect(await text(laptop)).not.toContain('Not uploaded yet')
  await press(laptop, 'Close')
  expect(await app.eval(() => [vaults.sync(1).value, vaults.sync(2).value].every(Boolean))).toBe(true)
  laptop = await first.page('vault.html#1')
  await shows(laptop, 'New keys for Home 2')
})

it('stops everywhere, and deletes what is stored', async () => {
  await goToSettings(laptop, 'Sync')
  await press(laptop, 'Stop syncing')
  await press(laptop, 'On all devices, and delete the files')
  await press(laptop, 'Stop and delete')
  await isOwner(laptop, 'not the password')
  await shows(laptop, 'This is not the master password of this vault.')
  await other.kill()
  await isOwner(laptop)
  // The same is still chosen for the next try.
  await shows(laptop, 'Sync is still on')
  await other.start()
  await press(laptop, 'Stop and delete')
  await shows(laptop, 'is only on this device.')
  expect(await app.eval(() => vaults.entries(1).value.length)).toBe(5)
})

it('asks nobody but the servers of the user', () => {
  const requests = proxy.requests()
  expect(requests.length).toBeGreaterThan(20)
  expect(requests.filter(address => ![server, other].some(server => address.startsWith(`${server.address}/`)))).toEqual([])
})
