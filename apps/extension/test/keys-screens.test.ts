import type { Browser, Page } from '@local/browser-tests'
import type { ShownKit } from './daily-help'
import { writeFileSync } from 'node:fs'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { describe, expect, it, onTestFinished } from 'vitest'
import { filmOf, LINK, pngOf } from './codes'
import { chooseFile, confirm, exportTo, fill, goToSettings, hasTitle, isOwner, openPopup, prepare, press, readKit, setPassword, shows, text, unlockWith } from './daily-help'
import { profileFolder } from './store-help'
import { add, lock, PASSWORD, SETUP_KEY, testWorker, unlock } from './vault-help'

// Kits, passwords and vaults as a whole in the shipped full page, used as a person does.

const NEXT = 'five fresh words for this'

/** Everything in the page, also what nobody sees. */
const source = (page: Page) => page.eval(() => document.documentElement.outerHTML)

/** A dialog that fades out still takes the clicks. */
async function isGone(page: Page, selector: string): Promise<void> {
  await expect.poll(() => page.eval(selector => document.querySelector(selector) === null, selector)).toBe(true)
}

function focused(page: Page) {
  return page.eval(() => document.activeElement === document.body
    ? 'nothing'
    : document.activeElement!.textContent.replaceAll(/\s+/g, ' ').trim())
}

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  async function start(profile?: string, address = 'vault.html', args: string[] = []): Promise<{ browser: Browser, page: Page }> {
    const browser = await launch({
      extension: 'shipped',
      chrome: version,
      profile,
      args,
    })
    onTestFinished(() => browser.close())
    return { browser, page: await browser.page(address) }
  }

  /** An open vault with two entries and nothing else. */
  async function withEntries(more?: (page: Page) => Promise<unknown>) {
    const profile = profileFolder()
    await prepare(profile, ['Personal'], async (page) => {
      await add(page, 1, 'GitHub')
      await add(page, 1, 'Google')
      await more?.(page)
    }, version)
    const { browser, page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitHub')
    return { profile, browser, page }
  }

  /** The same with a kit and a backup. */
  async function backedUp(kind: 'Normal · recommended' | 'Strict') {
    const opened = await withEntries()
    const { page } = opened
    await press(page, 'Back up now')
    await press(page, 'Save a recovery kit')
    await isOwner(page)
    await hasTitle(page, 'Choose a recovery kit')
    await press(page, kind)
    await press(page, 'Show my kit')
    const kit = await readKit(page)
    await confirm(page, kit)
    // The vault has entries, so the backup comes next.
    await hasTitle(page, 'Export an encrypted backup')
    const file = await exportTo(page, profileFolder())
    await press(page, 'Done')
    await shows(page, `Kit ${kit.id} opens it.`)
    return { ...opened, kit, file }
  }

  /** Restores on another computer, and gives what the page says. */
  async function opensElsewhere(file: string, { code }: ShownKit, password?: string): Promise<boolean> {
    const { browser, page } = await start()
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await fill(page, 'Kit code', code)
    await page.key('Enter')
    if (password) {
      await shows(page, 'This is a strict kit.')
      await fill(page, 'Master password', password)
      await page.key('Enter')
    }
    await expect.poll(() => text(page), { timeout: 15_000 }).toMatch(/on this device\?|did not open/)
    const opened = !(await text(page)).includes('did not open')
    await browser.close()
    return opened
  }

  it('leads from the first vault over its kit and entries to a backup that opens elsewhere', async () => {
    const { page } = await start()
    await press(page, 'Create a vault')
    await setPassword(page, PASSWORD)
    await press(page, 'Create vault')
    await hasTitle(page, 'Choose a recovery kit')
    await shows(page, 'Create a vault · 2 of 3')
    await press(page, 'Show my kit')
    const kit = await readKit(page)
    expect(kit.code).toMatch(/^(?:[0-9A-Z]{5}-){5}[0-9A-Z]{5}$/)
    await press(page, 'I saved it')
    await hasTitle(page, 'Check your saved kit')
    expect(await source(page)).not.toContain(kit.code.slice(0, 5))
    await press(page, 'Show kit again')
    expect(await readKit(page)).toEqual(kit)
    await confirm(page, kit)
    await shows(page, 'No codes in Personal yet')
    await expect.poll(() => focused(page)).toBe('Personal')
    for (const group of kit.code.split('-'))
      expect(await source(page)).not.toContain(group)

    await press(page, 'Add a code')
    await fill(page, 'Name', 'GitHub')
    await fill(page, 'Setup key', SETUP_KEY)
    await press(page, 'Save')
    await shows(page, 'Codes 1')
    await press(page, 'Back up now')
    await shows(page, `You saved kit ${kit.id}. You still need a backup that it opens.`)
    await press(page, 'Export a backup')
    const file = await exportTo(page, profileFolder())
    expect(await opensElsewhere(file, kit)).toBe(true)
  })

  it('wipes a kit when its vault locks, and then never counts it as saved', async () => {
    const { page } = await withEntries()
    await press(page, 'Back up now')
    await press(page, 'Save a recovery kit')
    await isOwner(page)
    await press(page, 'Show my kit')
    const { id, code } = await readKit(page)
    await page.eval(() => new BroadcastChannel('y3p').postMessage({ lock: 1 }))
    await hasTitle(page, 'Unlock')
    await shows(page, 'was locked before you confirmed its new recovery kit', 'body')
    expect(await source(page)).not.toContain(code.slice(0, 5))
    // Its name is as secret as it was before.
    await shows(page, 'Vault 01 was locked', 'body')
    expect(await source(page)).not.toContain('Personal')
    await unlockWith(page, PASSWORD)
    await shows(page, `Kit ${id} was made, but you did not confirm that you saved it.`)
    // Also not if the user skips the next one.
    await press(page, 'Save a recovery kit')
    await isOwner(page)
    await press(page, 'Show my kit')
    await readKit(page)
    await press(page, 'Skip for now')
    await press(page, 'Go back to my kit')
    await readKit(page)
    await press(page, 'Skip for now')
    await press(page, 'Skip without saving')
    await shows(page, 'Personal is not backed up')
  })

  it('replaces a kit, says before it what the old one still opens, and is right about that', async () => {
    const { page, kit, file } = await backedUp('Normal · recommended')
    await press(page, 'Make a new kit')
    await isOwner(page)
    await hasTitle(page, 'Make a new recovery kit')
    await shows(page, `they still open only with kit ${kit.id}`)
    await press(page, 'I just want another one')
    await press(page, 'Continue')
    const next = await readKit(page)
    expect(next.id).not.toBe(kit.id)
    await confirm(page, next)
    await hasTitle(page, 'New recovery kit saved')
    await press(page, 'Export a new backup')
    await hasTitle(page, 'Export an encrypted backup')
    const newer = await exportTo(page, profileFolder())
    expect(await opensElsewhere(file, kit)).toBe(true)
    expect(await opensElsewhere(file, next)).toBe(false)
    expect(await opensElsewhere(newer, next)).toBe(true)
    expect(await opensElsewhere(newer, kit)).toBe(false)
  })

  it('changes the password, and an old backup still opens with the old one, as it said', async () => {
    const { page, kit, file } = await backedUp('Strict')
    await press(page, 'Change password')
    await isOwner(page)
    await hasTitle(page, 'Why do you want a new password?')
    await press(page, 'I just want another one')
    await press(page, 'Continue')
    await shows(page, 'They still need your strict kit and the old password.')
    await setPassword(page, NEXT)
    await press(page, 'Change password')
    await hasTitle(page, 'Master password changed')
    await shows(page, 'Backups that you exported before still need the old password.')
    await press(page, 'Done')
    // The old export does not count any more.
    await shows(page, 'Personal is not backed up')
    await press(page, 'Lock Personal')
    await unlockWith(page, PASSWORD)
    await shows(page, 'Couldn’t unlock.')
    await unlockWith(page, NEXT)
    await shows(page, 'You still need a backup that it opens.')
    expect(await opensElsewhere(file, kit, PASSWORD)).toBe(true)
    expect(await opensElsewhere(file, kit, NEXT)).toBe(false)
  })

  it('copies everything to a vault with new keys, with its own kit and backup, and removes the old one', async () => {
    const { page } = await withEntries()
    // An unsaved form
    await press(page, 'Add a code')
    await fill(page, 'Name', 'Half')
    await page.eval(() => new Promise(resolve => setTimeout(resolve, 1000)))
    await page.eval(() => location.reload())
    await shows(page, 'New code: Half')
    await goToSettings(page, 'Backup and recovery')
    await press(page, 'Change password')
    await isOwner(page)
    await press(page, 'Someone may know it')
    await press(page, 'Continue')
    await hasTitle(page, 'A new password is not enough')
    await press(page, 'Copy everything to a new vault')
    await shows(page, 'y3p copies 2 entries')
    await shows(page, '1 unsaved form is not copied')
    await setPassword(page, PASSWORD)
    await press(page, 'Create and copy')
    await shows(page, 'This is the old password.')
    await setPassword(page, NEXT)
    await press(page, 'Create and copy')
    await hasTitle(page, 'Not everything was copied')
    await shows(page, 'Personal 2 has 2 entries from Personal.')
    await press(page, 'Save a recovery kit')
    await press(page, 'Show my kit')
    await confirm(page, await readKit(page))
    await exportTo(page, profileFolder())
    await press(page, 'Done')
    await hasTitle(page, 'What is left to do')
    await shows(page, '1 unsaved form was not copied')
    await press(page, 'Close')
    await shows(page, 'New keys for Personal 2: some steps are left')
    await shows(page, 'Codes 2')
    await shows(page, 'Last backup')

    await goToSettings(page, 'Manage vaults')
    await press(page, 'Remove Personal')
    await hasTitle(page, 'Remove Personal')
    await shows(page, 'Last backup Never')
    await fill(page, 'Type Personal to confirm', 'personal')
    await press(page, 'Move to Removed vaults')
    await shows(page, 'with the same capital letters')
    await fill(page, 'Type Personal to confirm', 'Personal')
    await press(page, 'Move to Removed vaults')
    await shows(page, '1 removed vault is still on this device.')
    // The form was only there, and still is.
    await press(page, 'Removed vaults')
    await press(page, 'Put back Vault 01')
    await unlockWith(page, PASSWORD)
    await shows(page, 'New code: Half')
  })

  it('never offers to remove an old vault that got something new after it was copied', async () => {
    const { browser, page } = await withEntries()
    await press(page, 'Add a code')
    await fill(page, 'Name', 'Half')
    await fill(page, 'Setup key', SETUP_KEY)
    await page.eval(() => new Promise(resolve => setTimeout(resolve, 1000)))
    await page.eval(() => location.reload())
    await shows(page, 'New code: Half')
    await goToSettings(page, 'Backup and recovery')
    await press(page, 'Change password')
    await isOwner(page)
    await press(page, 'Someone may know it')
    await press(page, 'Continue')
    await press(page, 'Copy everything to a new vault')
    await setPassword(page, NEXT)
    await press(page, 'Create and copy')
    await hasTitle(page, 'Not everything was copied')

    // As the page says, but in another tab
    const other = await browser.page('vault.html#1')
    await press(other, 'Go on with New code: Half')
    await press(other, 'Save')
    await shows(other, 'Codes 3')
    await shows(page, 'Personal has changed since it was copied')
    // Behind another tab, each click takes seconds.
    await other.close()
    await press(page, 'Save a recovery kit')
    await press(page, 'Show my kit')
    await confirm(page, await readKit(page))
    await exportTo(page, profileFolder())
    await press(page, 'Done')
    await hasTitle(page, 'What is left to do')
    await shows(page, 'What is new here is only in Personal. Move it to Personal 2, or change it there too. Half')
    expect(await page.eval(() => [
      ...document.querySelectorAll('button'),
    ].map(({ textContent }) => textContent.trim()))).not.toContain('Remove Personal')
    // The list, and an entry that ticks itself
    await press(page, 'See the list')
    await shows(page, '0 of 2')
    await press(page, 'Back')
    await press(page, 'Close')
    await press(page, 'Continue')
    await hasTitle(page, 'What is left to do')
    await press(page, 'Don’t show this guide any more')
    await expect.poll(() => text(page)).not.toContain('New keys for')
  })

  it('says before a vault is removed and deleted that a backup without a kit is of no help', async () => {
    const { page } = await withEntries()
    await goToSettings(page, 'Import and export')
    await press(page, 'Export encrypted backup')
    await exportTo(page, profileFolder(), 'Export anyway')
    await press(page, 'Done')
    await goToSettings(page, 'Manage vaults')
    await press(page, 'Remove Personal')
    await shows(page, 'Your last backup has no recovery kit It opens only with this vault on this device')
    await fill(page, 'Type Personal to confirm', 'Personal')
    await press(page, 'Move to Removed vaults')
    await press(page, 'Removed vaults')
    await press(page, 'Delete for good: Vault 01')
    await shows(page, 'It opens only with this vault on this device. Once the vault is deleted for good, nobody can open it.', '[role=alertdialog]')
    expect(await text(page, '[role=alertdialog]')).not.toContain('could bring it back')
  })

  it('says nothing about the kit and backup of a locked vault, and shows them after unlocking', async () => {
    const { page, kit } = await backedUp('Normal · recommended')
    await press(page, 'Lock Personal')
    await hasTitle(page, 'Unlock')
    expect(await text(page)).not.toMatch(/back(ed)? up/i)
    await goToSettings(page, 'Backup and recovery')
    await shows(page, 'Vault 01 is locked')
    expect(await text(page)).not.toMatch(/not backed up|None|Save a recovery kit/)
    await press(page, 'Unlock')
    await shows(page, 'Open Vault 01 to go on')
    await unlockWith(page, PASSWORD)
    await shows(page, `Kit ${kit.id} opens it.`)
  })

  it('imports into a locked vault as soon as it is open', async () => {
    const { page } = await withEntries()
    await press(page, 'Lock Personal')
    await goToSettings(page, 'Import and export')
    await press(page, 'Import from another app')
    await shows(page, 'Open Vault 01 to go on Then you can import into it.')
    await press(page, 'Cancel')
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitHub')
    await press(page, 'Lock Personal')
    await goToSettings(page, 'Import and export')
    await press(page, 'Import from another app')
    await unlockWith(page, PASSWORD)
    await hasTitle(page, 'Where do you import from')
  })

  it('goes back from a kit that was not made, without a warning, and to where the user was', async () => {
    const { page } = await withEntries()
    await press(page, 'Back up now')
    await press(page, 'Save a recovery kit')
    await isOwner(page)
    await hasTitle(page, 'Choose a recovery kit')
    await press(page, 'Cancel')
    await shows(page, 'Personal is not backed up')
    await expect.poll(() => focused(page)).toBe('Backup and recovery')
  })

  it('empties the passwords of a new vault when the computer locks', async () => {
    const { page } = await withEntries()
    await goToSettings(page, 'Manage vaults')
    await press(page, 'Create a vault')
    await setPassword(page, NEXT)
    const typed = () => page.eval(() => Array.from(document.querySelectorAll<HTMLInputElement>('input[type=password]'), ({ value }) => value))
    expect(await typed()).toEqual([NEXT, NEXT])
    await page.eval(() => new BroadcastChannel('y3p').postMessage({ computer: 'locked' }))
    await expect.poll(typed).toEqual(['', ''])
    await hasTitle(page, 'New vault')
  })

  it('opens a backup as a separate vault, without its kit', async () => {
    const { page, file } = await backedUp('Normal · recommended')
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await hasTitle(page, 'Personal is already here')
    await press(page, 'Open as a separate vault instead')
    await hasTitle(page, 'Open as a separate vault')
    await shows(page, 'The backup has 2 codes.')
    await press(page, 'Cancel')
    await hasTitle(page, 'Personal is already here')
    await press(page, 'Open as a separate vault instead')
    await setPassword(page, NEXT)
    await press(page, 'Create vault')
    await hasTitle(page, 'Everything was copied')
    await press(page, 'Not now')
    await shows(page, 'Codes 2')
    await press(page, 'Lock Personal from backup')
    await unlockWith(page, NEXT)
    await shows(page, 'GitHub')
  })

  it('makes, renames, removes and deletes vaults, down to none', async () => {
    const { page } = await withEntries()
    await goToSettings(page, 'Manage vaults')
    await press(page, 'Create a vault')
    await hasTitle(page, 'New vault')
    await fill(page, 'Vault name', 'Work')
    await setPassword(page, NEXT)
    await press(page, 'Create vault')
    await press(page, 'Skip for now')
    await press(page, 'Skip without saving')
    await shows(page, 'No codes in Work yet')
    await goToSettings(page, 'Manage vaults')
    await press(page, 'Rename Work')
    await fill(page, 'Vault name', 'Office')
    await press(page, 'Save')
    await shows(page, 'Office 02 Open')
    await isGone(page, '[role=dialog]')

    // One that is locked, as with a forgotten password
    await press(page, 'Lock Office')
    await press(page, 'Remove Vault 02')
    await fill(page, 'Type Vault 02 to confirm', 'Vault 02')
    await press(page, 'Move to Removed vaults')
    await press(page, 'Remove Personal')
    await fill(page, 'Type Personal to confirm', 'Personal')
    await press(page, 'Move to Removed vaults')
    await hasTitle(page, 'Welcome to y3p')
    await shows(page, 'Vault 01 is in “Removed vaults” now', 'body')
    expect(await source(page)).not.toContain('Personal')
    await shows(page, '2 removed vaults are still on this device.')
    await press(page, 'Removed vaults')
    await press(page, 'Delete for good: Vault 02')
    await shows(page, 'Last change:', '[role=alertdialog]')
    await shows(page, 'It was never backed up', '[role=alertdialog]')
    await press(page, 'Keep it')
    await isGone(page, '[role=alertdialog]')
    await press(page, 'Delete for good: Vault 02')
    await press(page, 'Delete for good')
    await shows(page, 'Vault 02 was deleted', 'body')
    await expect.poll(() => text(page)).not.toContain('Vault 02 Removed')
    await isGone(page, '[role=alertdialog]')
    await press(page, 'Put back Vault 01')
    await hasTitle(page, 'Unlock')
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitHub')
    await goToSettings(page, 'Manage vaults')
    expect(await text(page)).not.toContain('Removed vaults')
  })

  it('compares a removed vault with the same one that is in use again', async () => {
    const profile = profileFolder()
    await prepare(profile, ['Personal'], async (page) => {
      await add(page, 1, 'GitHub')
      await lock(page, 1)
      await (await testWorker(page)).eval(() => workerModules.keys.twin(1))
    }, version)
    await prepare(profile, [], async (page) => {
      await unlock(page, 1)
      await add(page, 1, 'Only in the removed one')
      await page.eval(() => vaults.removeVault(1))
    }, version)
    const { page } = await start(profile)
    await goToSettings(page, 'Manage vaults')
    await press(page, 'Removed vaults')
    await press(page, 'Compare Vault 01')
    await unlockWith(page, PASSWORD)
    await hasTitle(page, 'Compare with the removed vault')
    await press(page, 'Only in the removed one')
    await press(page, 'Save 1 change')
    await shows(page, 'Codes 2')
  })

  it('scans the kit of a backup from a picture, and puts back the vault that it is of', async () => {
    const { page, file, kit } = await backedUp('Normal · recommended')
    const folder = profileFolder()
    const picture = path.join(folder, 'kit.png')
    writeFileSync(picture, pngOf(kit.drawing))
    const login = path.join(folder, 'login.png')
    writeFileSync(login, pngOf(LINK))
    const { page: other } = await start()
    await press(other, 'Restore a backup')
    await chooseFile(other, file)
    await press(other, 'Scan the kit instead')
    await hasTitle(other, 'Scan your recovery kit')
    await chooseFile(other, login, 'Open or paste a picture')
    await shows(other, 'This QR code is not a recovery kit')
    await chooseFile(other, picture, 'Open or paste a picture')
    await hasTitle(other, 'Restore Personal on this device')
    expect(await source(other)).not.toContain(kit.code.slice(0, 5))

    await goToSettings(page, 'Manage vaults')
    await press(page, 'Remove Personal')
    await fill(page, 'Type Personal to confirm', 'Personal')
    await press(page, 'Move to Removed vaults')
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await hasTitle(page, 'This vault is in “Removed vaults”')
    await press(page, 'Put back')
    await unlockWith(page, PASSWORD)
    await hasTitle(page, 'Personal is already here')
  })

  it('opens a vault with a strict kit from the camera and the password', async () => {
    const { browser, profile, kit } = await backedUp('Strict')
    await browser.close()
    const film = path.join(profileFolder(), 'film.y4m')
    writeFileSync(film, filmOf([kit.drawing]))
    const { page } = await start(profile, 'vault.html#recover=1', [
      '--use-fake-ui-for-media-stream',
      '--use-fake-device-for-media-stream',
      `--use-file-for-fake-video-capture=${film}`,
    ])
    await press(page, 'Scan the kit instead')
    await press(page, 'Start camera')
    await shows(page, 'This is a strict kit.')
    expect(await page.eval(() => document.querySelector('video'))).toBe(null)
    await fill(page, 'Master password', 'not the right one')
    await page.key('Enter')
    await shows(page, 'This kit and this password don’t open this vault together.')
    await fill(page, 'Master password', PASSWORD)
    await page.key('Enter')
    await shows(page, 'GitHub')
  })

  it('leads from the popup to the state of the backup', async () => {
    const { browser, page } = await start()
    await hasTitle(page, 'Welcome to y3p')
    // As after a damage that nothing else could repair
    await page.eval(() => chrome.storage.local.set({
      place: { type: 'bucket', name: 'y3p' },
    }))
    await page.eval(() => location.reload())
    await press(page, 'Create a vault')
    await setPassword(page, PASSWORD)
    await press(page, 'Create vault')
    await press(page, 'Skip for now')
    await press(page, 'Skip without saving')
    await shows(page, 'Chrome may remove this vault.')
    for (const button of ['Not backed up', 'Export a backup']) {
      const popup = await openPopup(browser, page)
      await press(popup, button)
      await popup.closed()
      const opened = await browser.opened('vault.html')
      await shows(opened, 'Personal is not backed up')
      await opened.close()
    }
  })
})
