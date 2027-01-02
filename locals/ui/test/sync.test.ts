import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { extension } from './build'
import { arrive, nameOfFocus, openScreen, press, tabTo, textOf, titleOf, tooWide } from './setup-helpers'

let browser: Browser
beforeAll(async () => {
  browser = await launch({ extension, chrome: 'current' })
})
afterAll(() => browser?.close())

const open = (screen: string, state = '') => openScreen(browser, screen, state, 'sync.html')
const done = (page: Page) => page.eval(() => document.querySelector('#done')!.textContent)

async function fill(page: Page, field: string, text: string) {
  await tabTo(page, field)
  await page.type(text)
}

it('connects a server by keyboard alone, and then adds a device', async () => {
  const page = await open('ConnectSync')
  await arrive(page, 'Sync this vault')
  await press(page, 'Continue')
  await arrive(page, 'Connect a y3p server')
  await press(page, 'Connect')
  // The first empty field gets the focus, and says what it needs.
  await expect.poll(() => nameOfFocus(page)).toBe('Address of the server')
  expect(await textOf(page)).toContain('Type the invite.')
  expect(await done(page)).toBe('')
  await page.type('https://y3p.example.org')
  await fill(page, 'Invite', 'words')
  await page.key('Enter')
  expect(await done(page)).toBe('connect server')
  await arrive(page, 'Connected')
  expect(await textOf(page)).toContain('Sync is not a backup')
  await press(page, 'Add another device')
  await arrive(page, 'Add a device')
  const text = await textOf(page)
  expect(text).toContain('7M2KP-Q4XZT')
  expect(text).toMatch(/for another 9:\d\d\./)
  expect(text).toContain('Never send it')
})

it('offers the server of another vault first', async () => {
  const page = await open('ConnectSync', 'like')
  await press(page, 'Connect')
  await expect.poll(() => done(page)).toBe('connect like')
})

it('says in the web app that Google and Microsoft end the sign-in', async () => {
  for (const [state, type, name, time] of [
    [
      'website',
      'googleDrive',
      'Google Drive',
      'about an hour',
    ],
    [
      'website',
      'oneDrive',
      'OneDrive',
      'about a day',
    ],
    [
      '',
      'googleDrive',
      'Google Drive',
      null,
    ],
  ] as const) {
    const page = await open('ConnectSync', state)
    await page.click(`[role=radio][value=${type}]`)
    await press(page, 'Continue')
    await arrive(page, `Connect ${name}`)
    const text = await textOf(page)
    if (time)
      expect(text).toContain(`It ends after ${time}.`)
    else
      expect(text).not.toContain('a web app')
  }
})

it('says what Google sees before Google opens its window', async () => {
  const page = await open('ConnectSync')
  await page.click('[role=radio][value=googleDrive]')
  await press(page, 'Continue')
  await arrive(page, 'Connect Google Drive')
  expect(await textOf(page)).toContain('It can’t read your vault')
  expect(await done(page)).toBe('')
  await press(page, 'Connect Google Drive')
  await expect.poll(() => done(page)).toBe('connect googleDrive')
})

it('offers to sign in to Google where that helps', async () => {
  for (const state of ['driveSignIn', 'driveAccount', 'driveRefused']) {
    const page = await open('SyncSettings', state)
    await press(page, 'Sign in')
    await expect.poll(() => done(page), { message: state }).toBe('sign in')
  }
})

it('says why it did not connect, and keeps what was typed', async () => {
  const page = await open('ConnectSync', 'refused')
  expect(await textOf(page)).toContain('The server refuses this device')
  const denied = await open('ConnectSync', 'denied')
  expect(await textOf(denied)).toContain('Chrome was not allowed to reach the address')
})

it('ends a pairing code on the screen when the server ends it', async () => {
  const page = await open('AddDevice', 'over')
  const text = await textOf(page)
  expect(text).toContain('This pairing code is over.')
  expect(text).not.toContain('7M2KP')
  expect(await page.eval(() => document.documentElement.outerHTML)).not.toContain('y3p-pair:')
  await press(page, 'Make a new code')
  expect(await done(page)).toBe('again')

  // The code of a storage has its key, and never ends.
  expect(await textOf(await open('AddDevice', 's3'))).toContain('This code does not end by itself')
})

it('joins with a pairing code, or with a kit in place of the password', async () => {
  const page = await open('JoinVault')
  await arrive(page, 'Join a synced vault')
  await press(page, 'Continue')
  await expect.poll(() => nameOfFocus(page)).toBe('Pairing code')
  await page.type('y3p-pair:abc')
  await fill(page, 'Pairing password', '7M2KP-Q4XZT')
  await page.key('Enter')
  await arrive(page, 'Joining this vault')
  expect(await textOf(page)).toContain('Check this address. If you don’t know it, or didn’t make the code yourself, don’t go on.')
  await press(page, 'Join')
  await expect.poll(() => nameOfFocus(page)).toBe('Master password')
  await page.type('five words')
  await page.key('Enter')
  await expect.poll(() => done(page)).toBe('join as Chrome on Linux with password')

  const other = await open('JoinVault', 'found')
  await press(other, 'Use the recovery kit instead')
  await fill(other, 'Kit code', 'short')
  await other.key('Enter')
  expect(await textOf(other)).toContain('A kit code has 30 characters. You have typed 5.')
  expect(await done(other)).toBe('')
})

it('says that the pairing password is wrong, at its field', async () => {
  const page = await open('JoinVault', 'wrong')
  expect(await textOf(page)).toContain('This password doesn’t open this code.')
})

it('removes no entry that the user did not let go', async () => {
  const page = await open('GoingEntries', 'erased')
  expect(await titleOf(page)).toBe('Remove 6 entries here too?')
  expect(await textOf(page)).toContain('They would be erased for good.')
  await press(page, 'Keep all')
  await expect.poll(() => done(page)).toBe('keep 0 1 2 3 4 5')

  const some = await open('GoingEntries')
  await some.eval(() => document.querySelectorAll<HTMLElement>('[role=checkbox]')[1]!.click())
  await press(some, 'Keep 1, remove the others')
  await expect.poll(() => done(some)).toBe('keep 1')
})

it('asks for a new password or kit, and takes "Not now"', async () => {
  const page = await open('ConfirmAccess')
  await arrive(page, 'Do you know the new master password?')
  await press(page, 'Confirm')
  await expect.poll(() => nameOfFocus(page)).toBe('New master password')
  await page.type('new words')
  await page.key('Enter')
  await expect.poll(() => done(page)).toBe('confirm 9')
  const newer = await open('ConfirmAccess', 'newer')
  expect(await textOf(newer)).toContain('Update y3p')
  expect(await textOf(newer)).not.toContain('This is not the new password')
  const kit = await open('ConfirmAccess', 'noKit')
  expect(await titleOf(kit)).toBe('Personal has no recovery kit any more')
  await press(kit, 'Go on without a kit')
  await expect.poll(() => done(kit)).toBe('seen')
})

it.each([
  ['permission', 'Allow access', 'allow'],
  ['full', 'Try again', 'now'],
  ['synced', 'Sync now', 'now'],
  ['unreachable', 'Sync now', 'now'],
])('leads on from the state %s', async (state, button, what) => {
  const page = await open('SyncSettings', state)
  await press(page, button)
  await expect.poll(() => done(page)).toBe(what)
})

it('says why it does not sync, and when it did', async () => {
  const text = await textOf(await open('SyncSettings', 'unreachable'))
  expect(text).toContain('Can’t connect to the server')
  expect(text).toContain('y3p tries again in 5 minutes.')
  expect(text).toContain('(5 minutes ago)')
  // Also while it is paused
  expect(await textOf(await open('SyncSettings', 'full'))).toContain('(5 minutes ago)')
})

it('renames this device, also when another one has its name', async () => {
  const page = await open('SyncSettings', 'sameName')
  expect(await textOf(page)).toContain('Another device is also called Chrome on Windows.')
  await press(page, 'Rename this device')
  await expect.poll(() => nameOfFocus(page)).toBe('Device name')
  expect(await page.eval(() => document.querySelector<HTMLInputElement>('[role=dialog] input')!.value)).toBe('Chrome on Windows')
  await page.eval(() => document.querySelector<HTMLInputElement>('[role=dialog] input')!.select())
  await page.type('Laptop')
  await page.key('Enter')
  await expect.poll(() => done(page)).toBe('rename Laptop')
  await page.key('Escape')
  // It keeps the focus until it has faded out.
  await expect.poll(() => page.eval(() => document.querySelector('[role=dialog]'))).toBeNull()
  await press(page, 'Look at your devices')
  await arrive(page, 'Devices')
})

it('has room for everything in a narrow window with large text', async () => {
  for (const [screen, state] of [
    ['ConnectSync', 'refused'],
    ['AddDevice', ''],
    ['AddDevice', 's3'],
    ['JoinVault', 'strict'],
    ['GoingEntries', 'tooLarge'],
    ['ConfirmAccess', 'kit'],
    ['SyncSettings', 'removed'],
    ['SyncSettings', 'sameName'],
  ] as const)
    expect(await tooWide(await open(screen, state)), `${screen} ${state}`).toEqual([])
})

it('asks what became of a device before it removes it, and offers those that it added', async () => {
  const page = await open('Devices')
  expect(await textOf(page)).toContain('Its file still opens with the old master password.')
  expect(await textOf(page)).toContain('It has access, but it is not in Personal.')
  expect(await textOf(page)).toContain('It was added by a device that is not in Personal.')
  await press(page, 'Remove Chrome on Windows')
  await arrive(page, 'Remove Chrome on Windows?')
  await press(page, 'Remove')
  expect(await textOf(page)).toContain('Choose one: it decides what helps.')
  expect(await done(page)).toBe('')
  await tabTo(page, 'I still have it')
  expect(await textOf(page)).not.toContain('Also remove others')
  await page.key('ArrowDown')
  await expect.poll(() => textOf(page)).toContain('Removing it is not enough')
  await expect.poll(() => textOf(page)).toContain('Also remove others')
  await tabTo(page, 'Old laptop')
  await page.key(' ')
  await press(page, 'Remove')
  await expect.poll(() => done(page)).toBe('remove b2,d4,e5')
})

it('names each key of S3 that a removed device has', async () => {
  const page = await open('Devices', 's3')
  await press(page, 'Remove Chrome on Windows')
  await arrive(page, 'Remove Chrome on Windows?')
  expect(await textOf(page)).toContain('The storage can’t lock it out')
  expect(await textOf(page)).toContain('It can still write in the place before')
})

it('stops only here unless something else is chosen', async () => {
  const page = await open('StopSync')
  await press(page, 'Stop syncing')
  await expect.poll(() => done(page)).toBe('stop here')
  const other = await open('StopSync')
  await tabTo(other, 'Only on this device')
  await other.key('ArrowDown')
  await expect.poll(() => nameOfFocus(other)).toBe('On all devices')
  await other.key('ArrowDown')
  await expect.poll(() => textOf(other)).toContain('You have no backup file')
  await press(other, 'Stop and delete')
  await expect.poll(() => done(other)).toBe('stop delete')
})

it('moves to another storage, or takes a new key or address', async () => {
  const page = await open('MoveSync', 's3')
  await arrive(page, 'Move or change access')
  await press(page, 'Continue')
  await arrive(page, 'Sync this vault')

  const key = await open('MoveSync', 's3')
  await tabTo(key, 'Another storage or server')
  await key.key('ArrowDown')
  await expect.poll(() => key.eval(() => document.activeElement!.getAttribute('aria-checked'))).toBe('true')
  expect(await nameOfFocus(key)).toBe('Another key for the same storage')
  await press(key, 'Continue')
  await arrive(key, 'A new key')
  await press(key, 'Change')
  await expect.poll(() => nameOfFocus(key)).toBe('Key ID')
  await key.type('id')
  await fill(key, 'Secret key', 'secret')
  await key.key('Enter')
  await expect.poll(() => done(key)).toBe('key')
})

it('follows with an update code only after the address was shown', async () => {
  const page = await open('MoveSync', 'code')
  await arrive(page, 'Type the update code')
  await press(page, 'Continue')
  await expect.poll(() => nameOfFocus(page)).toBe('Update code')
  await page.type('y3p-store:abc')
  await fill(page, 'Password of the code', '7M2KP-Q4XZT')
  await page.key('Enter')
  await arrive(page, 'Follow to the new place')
  expect(await done(page)).toBe('open y3p-store:abc 7M2KP-Q4XZT')
  expect(await textOf(page)).toContain('https://y3p.example.org')
  await press(page, 'Go on')
  await expect.poll(() => done(page)).toBe('follow')
  expect(await textOf(await open('MoveSync', 'wrong'))).toContain('This password doesn’t open this code, or the code is for another vault.')
})

it('makes a code for each device of a server, and one for all with S3', async () => {
  const page = await open('UpdateCodes')
  await arrive(page, 'Bring your other devices along')
  await press(page, 'Make a code for Chrome on Windows')
  await arrive(page, 'Update code for Chrome on Windows')
  expect(await textOf(page)).toMatch(/for another 9:\d\d\./)
  const s3 = await open('UpdateCodes', 's3')
  await press(s3, 'Make a code')
  await expect.poll(() => done(s3)).toBe('make null')
})

it('offers to delete the old files only when all devices have moved', async () => {
  const page = await open('SyncSettings', 'moving')
  expect(await textOf(page)).toContain('Still missing: Chrome on Windows and A device without a known name.')
  expect(await textOf(page)).not.toContain('Delete the old files')
  await press(page, 'Update codes')
  await arrive(page, 'Bring your other devices along')
  const all = await open('SyncSettings', 'allMoved')
  await press(all, 'Delete the old files')
  await expect.poll(() => done(all)).toBe('leave old true')
})
