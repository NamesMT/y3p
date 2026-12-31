import type { Browser, Page } from '@local/browser-tests'
import type { KitKind } from '@y3p/core'
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fullVault, withLaterPassword } from '@local/app/backup/testing'
import { addAndRemove } from '@local/app/backup/testing-devices'
import { launch } from '@local/browser-tests'
import { loadCore, toUtf8 } from '@y3p/core'
import { describe, expect, it, onTestFinished } from 'vitest'
import { forge } from '../../../packages/core/src/testing'
import { PARTS } from './codes'
import { chooseFile, exportTo, fill, goToSettings, hasTitle, prepare, press, setPassword, shows, text, unlockWith } from './daily-help'
import { profileFolder } from './store-help'
import { add, lock, PASSWORD, SETUP_KEY, testWorker, unlock } from './vault-help'

// The pages about backups in the shipped full page, used as a person does. Only the dialog of Chrome for saving is
// replaced, by a file in the private file storage of the page.

const NEW_PASSWORD = 'five fresh words for this'

interface Kit { number: number, code: string, id: string }

async function withKit(page: Page, kind: KitKind): Promise<Kit> {
  const worker = await testWorker(page)
  const { number, code } = await worker.eval((kind, password) => workerModules.store.createWithKit(kind, password), kind, PASSWORD)
  await unlock(page, number)
  const id = await page.eval(number => vaults.kit(number).value!.id, number)
  await worker.eval((id, number) => workerModules.store.confirmKit(id, number), id, number)
  await unlock(page, number)
  return { number, code, id }
}

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  async function start(profile?: string, address = 'vault.html'): Promise<{ browser: Browser, page: Page }> {
    const browser = await launch({ extension: 'shipped', chrome: version, profile })
    onTestFinished(() => browser.close())
    return { browser, page: await browser.page(address) }
  }

  /** A profile with a vault, its kit and one entry, and a backup of it. */
  async function exported(kind: KitKind) {
    const profile = profileFolder()
    const kit = (await prepare(profile, [], async (page) => {
      const kit = await withKit(page, kind)
      await add(page, 1, 'GitHub')
      return kit
    }, version))!
    const { browser, page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitHub')
    await press(page, 'Back up now')
    await shows(page, `You saved kit ${kit.id}.`)
    await press(page, 'Export a backup')
    await hasTitle(page, 'Export an encrypted backup')
    const file = await exportTo(page, profileFolder())
    await shows(page, `you need kit ${kit.id}`)
    await press(page, 'Done')
    await shows(page, `Kit ${kit.id} opens it.`)
    return { profile, kit, browser, page, file }
  }

  it.each(['normal', 'strict'] as const)('exports, and restores with a %s kit in a new profile', async (kind) => {
    const { browser, file, kit } = await exported(kind)
    await browser.close()
    const { page } = await start()
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await shows(page, `that is kit ${kit.id}`)
    await fill(page, 'Kit code', `${kit.code.slice(0, -1)}${kit.code.endsWith('A')
      ? 'B'
      : 'A'}`)
    await page.key('Enter')
    await shows(page, 'There is a typing mistake in the code.')
    await fill(page, 'Kit code', kit.code)
    await page.key('Enter')
    if (kind === 'strict') {
      await shows(page, 'This is a strict kit.')
      await fill(page, 'Master password', 'not the right password')
      await page.key('Enter')
      await shows(page, 'don’t open this backup together')
      await fill(page, 'Master password', PASSWORD)
      await page.key('Enter')
    }
    await hasTitle(page, `Restore With a ${kind} kit on this device`)
    await shows(page, 'and has 1 code')
    await fill(page, 'New device name', 'Phone')
    if (kind === 'normal') {
      await fill(page, 'Master password', NEW_PASSWORD)
      await fill(page, 'Confirm password', NEW_PASSWORD)
    }
    await press(page, 'Restore this vault')
    await shows(page, 'GitHub')
    await shows(page, 'Not backed up')
    await press(page, `Lock With a ${kind} kit`)
    await unlockWith(page, kind === 'normal'
      ? NEW_PASSWORD
      : PASSWORD)
    await shows(page, 'GitHub')
  })

  it('says why a file does not open, and takes another one', async () => {
    const { page, file } = await exported('normal')
    const folder = profileFolder()
    const damaged = path.join(folder, 'damaged.y3p')
    const bytes = readFileSync(file)
    bytes[bytes.length - 1]! ^= 1
    writeFileSync(damaged, bytes)
    const other = path.join(folder, 'other.y3p')
    writeFileSync(other, 'a shopping list')
    await press(page, 'Restore a backup')
    await chooseFile(page, other)
    await hasTitle(page, 'Couldn’t read this file')
    await shows(page, 'It is not a backup of y3p, or it is damaged.')
    await chooseFile(page, damaged, 'Choose another file')
    await hasTitle(page, 'Couldn’t read this file')
    await chooseFile(page, file, 'Choose another file')
    await hasTitle(page, 'With a normal kit is already here')
    await shows(page, 'Nothing to bring back')
    await press(page, 'Done')
    await shows(page, 'Backup and recovery')
  })

  it('compares after unlocking, brings a value back, and has the state before it as an earlier copy', async () => {
    const { browser, profile, file } = await exported('normal')
    await browser.close()
    await prepare(profile, [], async (page) => {
      await unlock(page, 1)
      await page.eval(async () => {
        const [entry] = vaults.entries(1).value
        await vaults.run(1, 'trash', [entry!.id])
      })
      await add(page, 1, 'Later')
    }, version)
    const { page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await press(page, 'Back up again')
    await press(page, 'Restore a backup')
    // Another page locks the vault before the file is chosen.
    await page.eval(() => new BroadcastChannel('y3p').postMessage({ lock: 1 }))
    await chooseFile(page, file)
    await shows(page, 'Open Vault 01 to go on')
    await unlockWith(page, PASSWORD)
    await hasTitle(page, 'With a normal kit is already here')
    await press(page, 'GitHub')
    await press(page, 'Save 1 change')
    await shows(page, 'Codes 2')
    await shows(page, 'Saved to With a normal kit', 'body')
    // The text about it goes with the vault.
    await page.eval(() => new BroadcastChannel('y3p').postMessage({ lock: 1 }))
    await hasTitle(page, 'Unlock')
    expect(await page.eval(() => document.body.textContent)).not.toContain('With a normal kit')
    await unlockWith(page, PASSWORD)
    await shows(page, 'Codes 2')
    await press(page, 'Back up again')

    await press(page, 'Earlier copies')
    await shows(page, 'Before you brought values back')
    await page.click('li button')
    await hasTitle(page, 'Compare with an earlier copy')
    // A locked vault clears the page.
    await page.eval(() => new BroadcastChannel('y3p').postMessage({ lock: 1 }))
    await hasTitle(page, 'Unlock')
    expect(await text(page)).not.toContain('earlier copy')
  })

  it('leads from the settings to the lock screen if the vault of the backup is locked', async () => {
    const { page, file } = await exported('normal')
    await page.eval(() => new BroadcastChannel('y3p').postMessage({ lock: 1 }))
    await hasTitle(page, 'Unlock')
    await goToSettings(page, 'Manage vaults')
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await shows(page, 'Open Vault 01 to go on')
    await unlockWith(page, PASSWORD)
    await hasTitle(page, 'With a normal kit is already here')
  })

  it('drops a typed kit when the computer locks, and says that nothing was saved if the vault locks before the export', async () => {
    const { browser, page, file, kit } = await exported('strict')
    await press(page, 'Export a new backup')
    await page.eval(() => {
      window.showSaveFilePicker = async ({ suggestedName }) => {
        new BroadcastChannel('y3p').postMessage({ lock: 1 })
        await new Promise(resolve => setTimeout(resolve, 1500))
        return await (await navigator.storage.getDirectory()).getFileHandle(suggestedName, { create: true })
      }
    })
    await press(page, 'Export encrypted backup')
    await hasTitle(page, 'Unlock')
    await shows(page, 'The backup was not saved.', 'body')
    await browser.close()

    const { page: other } = await start()
    await press(other, 'Restore a backup')
    await chooseFile(other, file)
    await fill(other, 'Kit code', kit.code)
    await other.key('Enter')
    await shows(other, 'This is a strict kit.')
    await fill(other, 'Master password', PASSWORD)
    await other.eval(() => new BroadcastChannel('y3p').postMessage({ computer: 'locked' }))
    await shows(other, '0 of 30 characters')
    expect(await other.eval(() => Array.from(document.querySelectorAll('input:not([type=file])'), input => (input as HTMLInputElement).value))).toEqual([''])
  })

  it.each([
    ['copyNewer', 'copy'],
    ['copyDifferent', 'database'],
    ['olderThanMark', 'copy'],
    ['missing', 'copy'],
    ['copyNewer', 'kit'],
  ] as const)('leads from %s through the %s to a working vault', async (how, way) => {
    const profile = profileFolder()
    const { code } = (await prepare(profile, [], async (page) => {
      const kit = await withKit(page, 'normal')
      await add(page, 1, 'First')
      const worker = await testWorker(page)
      await worker.eval(() => workerModules.backups.remember())
      await add(page, 1, 'Second')
      await lock(page, 1)
      await worker.eval(how => workerModules.backups.damage(how), how)
      if (how === 'olderThanMark') {
        await page.eval(async () => {
          const { 'mark-1': mark } = await chrome.storage.local.get<Record<string, { count: number }>>('mark-1')
          await chrome.storage.local.set({
            'mark-1': { ...mark, count: mark!.count + 1 },
          })
        })
      }
      return kit
    }, version))!
    // As "Use a recovery kit code" in the popup does it
    const { page } = await start(profile, way === 'kit'
      ? 'vault.html#recover=1'
      : undefined)
    await hasTitle(page, {
      copyNewer: 'Vault 01 went back to an older state',
      copyDifferent: 'There are two states of Vault 01',
      olderThanMark: 'The last changes to Vault 01 are missing',
      missing: 'Vault 01 is missing',
    }[how])
    await press(page, way === 'database'
      ? 'Use the database'
      : 'Use the second copy')
    if (way === 'database') {
      await hasTitle(page, 'Vault 01 goes on with the database')
      await press(page, 'Compare them')
      await unlockWith(page, PASSWORD)
      await hasTitle(page, 'Compare with the other copy')
      await press(page, 'Second')
      await press(page, 'Save 1 change')
    }
    else if (way === 'kit') {
      await fill(page, 'Kit code', code)
      await page.key('Enter')
      await hasTitle(page, 'Set a new master password')
      await fill(page, 'Master password', NEW_PASSWORD)
      await fill(page, 'Confirm password', NEW_PASSWORD)
      await press(page, 'Set password')
      await hasTitle(page, 'Master password changed')
      await press(page, 'Done')
      // The page chose "Every time", so it is not the setting now.
      expect((await page.eval(() => chrome.storage.local.get<Record<string, { lockAfter?: unknown }>>('settings-1')))['settings-1']?.lockAfter).not.toBe('everyTime')
    }
    else {
      await unlockWith(page, 'not the right password')
      await shows(page, 'Couldn’t unlock.')
      await unlockWith(page, PASSWORD)
    }
    if (way !== 'database' && how !== 'missing') {
      await hasTitle(page, 'With a normal kit goes on with the second copy')
      await press(page, 'Compare them')
      await hasTitle(page, 'Compare with the other copy')
      await press(page, 'Done')
    }
    await shows(page, 'First')
    await shows(page, 'Second')
    await page.eval(() => location.reload())
    // After the kit, no other page has the key.
    if (way !== 'kit') {
      await shows(page, 'Second')
      await press(page, 'Lock With a normal kit')
    }
    await hasTitle(page, 'Unlock')
    await unlockWith(page, way === 'kit'
      ? NEW_PASSWORD
      : PASSWORD)
    await shows(page, 'Second')
  })

  it.each(['restore', 'forget'] as const)('has a way on for a vault that is gone: %s', async (way) => {
    const { browser, profile, file, kit } = await exported('normal')
    await browser.close()
    await prepare(profile, [], async page => await (await testWorker(page)).eval(() => workerModules.store.erase(1)), version)
    const { page } = await start(profile)
    await hasTitle(page, 'Vault 01 is missing')
    if (way === 'forget') {
      await press(page, 'Stop showing this vault')
      await press(page, 'Stop showing it')
      await hasTitle(page, 'Welcome to y3p')
      return
    }
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await fill(page, 'Kit code', kit.code)
    await page.key('Enter')
    await fill(page, 'Master password', NEW_PASSWORD)
    await fill(page, 'Confirm password', NEW_PASSWORD)
    await press(page, 'Restore this vault')
    await shows(page, 'GitHub')
    expect(await text(page)).not.toContain('Vault 01')
  })

  it('opens an earlier copy with the kit if nothing else is left of a vault', async () => {
    const { browser, profile, kit } = await exported('normal')
    await browser.close()
    await prepare(profile, [], async (page) => {
      await unlock(page, 1)
      await add(page, 1, 'Later')
      await add(page, 1, 'Last')
      await lock(page, 1)
      await (await testWorker(page)).eval(() => workerModules.backups.onlyEarlier())
    }, version)
    const { page } = await start(profile)
    await hasTitle(page, 'Vault 01 is missing')
    await shows(page, 'There is no second copy, but an earlier copy from')
    await press(page, 'Stop showing this vault')
    await shows(page, 'What is left of it on this device can’t be opened after that', '[role=alertdialog]')
    await press(page, 'Keep showing it')
    // A click while it fades out is lost.
    await expect.poll(() => page.eval(() => document.querySelector('[role=alertdialog]') === null)).toBe(true)
    await press(page, 'Open the earlier copy')
    await hasTitle(page, 'Open an earlier copy')
    await shows(page, 'Use the last recovery kit of the vault.')
    await fill(page, 'Kit code', kit.code)
    await page.key('Enter')
    await fill(page, 'Master password', NEW_PASSWORD)
    await fill(page, 'Confirm password', NEW_PASSWORD)
    await press(page, 'Restore this vault')
    await shows(page, 'GitHub')
    await shows(page, 'Later')
    expect(await text(page)).not.toContain('Last')
    await page.eval(() => location.reload())
    await shows(page, 'Later')
  })

  it('offers what survived for comparing after a backup replaced a missing vault', async () => {
    const { browser, profile, file, kit } = await exported('strict')
    await browser.close()
    await prepare(profile, [], async (page) => {
      await unlock(page, 1)
      await add(page, 1, 'Later')
      await lock(page, 1)
      await (await testWorker(page)).eval(() => workerModules.backups.damage('missing'))
    }, version)
    const { page } = await start(profile)
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await fill(page, 'Kit code', kit.code)
    await page.key('Enter')
    await shows(page, 'This is a strict kit.')
    await fill(page, 'Master password', PASSWORD)
    await page.key('Enter')
    await press(page, 'Restore this vault')
    await hasTitle(page, 'With a strict kit was restored')
    await press(page, 'Compare them')
    await hasTitle(page, 'Compare with the other copy')
    await press(page, 'Later')
    await press(page, 'Save 1 change')
    await shows(page, 'Codes 2')
  })

  it('says which removed devices can come back', async () => {
    const { vault, kit } = (await loadCore()).createVault({
      password: toUtf8(PASSWORD),
      setting: 'lowMemory',
      vaultName: 'Home',
      deviceName: 'Laptop',
      kit: 'strict',
      clock: { storageMs: null, jumpedMs: 0n },
    })
    addAndRemove(await loadCore(), vault, null, 'Old phone')
    const file = path.join(profileFolder(), 'removed.y3p')
    writeFileSync(file, vault.seal(null).file)
    const { page: restoring } = await start()
    await press(restoring, 'Restore a backup')
    await chooseFile(restoring, file)
    await fill(restoring, 'Kit code', kit!.code)
    await restoring.key('Enter')
    await shows(restoring, 'This is a strict kit.')
    await fill(restoring, 'Master password', PASSWORD)
    await restoring.key('Enter')
    await press(restoring, 'Restore this vault')
    await hasTitle(restoring, 'Home was restored')
    await shows(restoring, 'Old phone had been removed from Home')
    await press(restoring, 'Done')

    const profile = profileFolder()
    await prepare(profile, [], async (page) => {
      await withKit(page, 'normal')
      await lock(page, 1)
      await (await testWorker(page)).eval(async (password) => {
        await workerModules.backups.addAndRemove(password, 'Old phone')
        await workerModules.backups.damage('missing')
      }, PASSWORD)
    }, version)
    const { page } = await start(profile)
    await press(page, 'Use the second copy')
    await unlockWith(page, PASSWORD)
    await hasTitle(page, 'With a normal kit goes on with the second copy')
    await shows(page, 'Old phone had been removed from With a normal kit')
    await press(page, 'Done')
  })

  it('never counts an empty vault, a cancelled dialog or a download as a backup', async () => {
    const profile = profileFolder()
    await prepare(profile, ['Personal'], undefined, version)
    const { browser, page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await press(page, 'Back up now')
    await shows(page, 'Save a recovery kit first')
    await browser.close()

    await prepare(profile, [], async (page) => {
      const { number } = await withKit(page, 'normal')
      return number
    }, version)
    const { page: next } = await start(profile, 'vault.html#2')
    await unlockWith(next, PASSWORD)
    await press(next, 'Back up now')
    await press(next, 'Export a backup')
    await hasTitle(next, 'Nothing to back up yet')
    await press(next, 'Not now')
    await shows(next, 'You still need a backup')
  })

  it('speaks of deleting what the codes came from only when a backup has them', async () => {
    const profile = profileFolder()
    await prepare(profile, [], async page => void await withKit(page, 'normal'), version)
    const { page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await press(page, 'Import')
    await press(page, 'Google Authenticator Scan the QR codes that your phone shows, or open pictures of them')
    await press(page, 'Paste a link')
    await fill(page, 'Setup link', PARTS[0].text)
    await press(page, 'Read the link')
    await press(page, 'Go on without the rest')
    await press(page, 'Import 2 codes')
    await hasTitle(page, '2 codes added')
    expect(await text(page)).not.toMatch(/delete/i)
    // Also if the backup comes later
    await press(page, 'Open codes')
    await shows(page, 'Back up now', 'body')
    expect(await text(page, 'body')).not.toContain('delete the export file')
    await press(page, 'Back up now')
    await shows(page, 'You still need a backup')
    await press(page, 'Export a backup')
    await hasTitle(page, 'Export an encrypted backup')
    await exportTo(page, profileFolder())
    await press(page, 'Done')
    await shows(page, 'delete the export file and every picture of the QR codes', 'body')
    await press(page, 'Got it')
    await expect.poll(() => text(page, 'body')).not.toContain('delete the export file')
  })

  it('stays not backed up if the dialog is cancelled, the file is only handed over, or the export is skipped', async () => {
    const profile = profileFolder()
    await prepare(profile, [], async (page) => {
      await withKit(page, 'normal')
      await add(page, 1, 'GitHub')
    }, version)
    const { page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await press(page, 'Back up now')
    await press(page, 'Export a backup')
    await hasTitle(page, 'Export an encrypted backup')
    await page.eval(() => {
      window.showSaveFilePicker = async () => {
        throw new DOMException('Cancelled', 'AbortError')
      }
    })
    await press(page, 'Export encrypted backup')
    await hasTitle(page, 'Export an encrypted backup')
    await page.eval(() => {
      window.showSaveFilePicker = undefined
      HTMLAnchorElement.prototype.click = () => {}
    })
    await press(page, 'Export encrypted backup')
    await hasTitle(page, 'Now choose the file once more')
    await press(page, 'Not now')
    await press(page, 'Export a backup')
    await press(page, 'Skip for now')
    await hasTitle(page, 'Skip the backup?')
    await press(page, 'Skip without a backup')
    await shows(page, 'With a normal kit is not backed up')
  })

  it('exports without encryption, but only after the master password and a second step', async () => {
    const profile = profileFolder()
    await prepare(profile, [], async (page) => {
      await withKit(page, 'normal')
      await add(page, 1, 'GitHub')
      const file = readFileSync(new URL('../../../crates/y3p-import/tests/files/bitwarden-passkey.json', import.meta.url))
      await page.eval(async (bytes) => {
        const read = await modules.readOnce({
          type: 'file',
          file: new Blob([
            Uint8Array.fromBase64(bytes),
          ]),
          password: null,
        }, modules.FILE_LIMIT)
        if ('problem' in read)
          throw new Error(read.problem)
        await modules.review(vaults, 1, read.found).add([0])
      }, file.toString('base64'))
    }, version)
    const { browser, page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitHub')
    await goToSettings(page, 'Import and export')
    await press(page, 'Export without encryption')
    await hasTitle(page, 'Export without encryption')
    await page.eval(() => {
      window.showSaveFilePicker = async ({ suggestedName }) =>
        await (await navigator.storage.getDirectory()).getFileHandle(suggestedName, { create: true })
    })
    await fill(page, 'Master password', 'not the password')
    await press(page, 'Continue')
    await shows(page, 'This is not the master password of this vault.')
    expect(await text(page)).not.toContain('Save without encryption')
    await fill(page, 'Master password', PASSWORD)
    await press(page, 'Continue')
    await hasTitle(page, 'Save this file without encryption?')
    await shows(page, 'The file will have 2 entries')
    await press(page, 'Save without encryption')
    await hasTitle(page, 'Saved without encryption')
    const files = await page.eval(async () => {
      const files: [string, string][] = []
      for await (const [name, handle] of (await navigator.storage.getDirectory()).entries()) {
        if (name.includes('NOT-ENCRYPTED'))
          files.push([name, await (await (handle as FileSystemFileHandle).getFile()).text()])
      }
      return files
    })
    expect(files).toHaveLength(1)
    expect(files[0]![0]).toMatch(/^y3p-\d{4}-\d\d-\d\d-\d{4}-NOT-ENCRYPTED\.json$/)
    expect(JSON.parse(files[0]![1])).toMatchObject({
      format: 'y3p-export',
      complete: true,
      entries: expect.arrayContaining([
        expect.objectContaining({ name: 'GitHub', passkey: null }),
        expect.objectContaining({
          name: 'Forum',
          passkey: expect.objectContaining({
            algorithm: 'ES256',
            rpId: 'forum.example',
            counter: 'time',
            privateKey: expect.stringMatching(/^MIGH/),
          }),
        }),
      ]),
    })
    await press(page, 'Done')
    // It is no backup, and the step does not outlive a lock.
    await shows(page, 'Back up now', 'body')
    for (const choice of ['Only the passwords, as CSV', 'Only the codes, as setup links']) {
      await press(page, 'Export without encryption')
      await press(page, choice)
      await fill(page, 'Master password', PASSWORD)
      await press(page, 'Continue')
      const empty = choice.endsWith('CSV')
      await hasTitle(page, empty ? 'Nothing to export' : 'Save this file without encryption?')
      await shows(page, '1 passkey will be left out. Only JSON includes passkeys.')
      await press(page, empty ? 'Done' : 'Cancel')
    }
    await press(page, 'Export without encryption')
    await fill(page, 'Master password', PASSWORD)
    await press(page, 'Continue')
    await hasTitle(page, 'Save this file without encryption?')
    const other = await browser.page('vault.html')
    await press(other, 'Lock With a normal kit')
    await hasTitle(other, 'Unlock')
    await other.close()
    await expect.poll(() => text(page, 'body')).not.toContain('Save this file without encryption?')
    await press(page, 'Export without encryption')
    await unlockWith(page, PASSWORD)
    await shows(page, 'Back up now', 'body')
    expect(await text(page, 'body')).not.toContain('Save this file without encryption?')
  })

  it('shows a backup of a newer version, but never restores it', async () => {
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
    const file = path.join(profileFolder(), 'newer.y3p')
    writeFileSync(file, forge(vault.seal(null).file, vault.sessionKey(), 2))
    const { page } = await start()
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await fill(page, 'Kit code', kit!.code)
    await page.key('Enter')
    await hasTitle(page, 'Home, from a backup')
    expect(await text(page)).not.toContain('hidden value')
    await page.click('[role=row] [role=gridcell]')
    await press(page, 'Show')
    await shows(page, 'hidden value')
    // The computer locks.
    await page.eval(() => new BroadcastChannel('y3p').postMessage({ computer: 'locked' }))
    await hasTitle(page, 'Welcome to y3p')
    expect(await text(page)).not.toContain('hidden value')
  })

  it('shows all of a backup that is too full to restore, and copies it into a new vault', async () => {
    const { file: bytes, code } = fullVault(await loadCore(), PASSWORD, (vault) => {
      const secret = {
        type: 'otp' as const,
        secret: new Uint8Array(20).fill(7),
        algorithm: 'sha1' as const,
        digits: 6,
        period: 30,
      }
      vault.addEntry('code', [
        { type: 'name', value: 'Shop' },
        secret,
      ])
      const bank = vault.addEntry('token', [
        { type: 'name', value: 'Bank' },
        {
          type: 'token',
          value: toUtf8('first pineapple'),
        },
      ])
      vault.edit(bank, [
        {
          type: 'token',
          value: toUtf8('second pineapple'),
        },
      ])
      vault.trash(vault.addEntry('token', [
        { type: 'name', value: 'Thrown away' },
        {
          type: 'token',
          value: toUtf8('old pineapple'.padEnd(60_000)),
        },
      ]))
    })
    const file = path.join(profileFolder(), 'full.y3p')
    writeFileSync(file, bytes)
    const { page } = await start()
    await press(page, 'Restore a backup')
    await chooseFile(page, file)
    await fill(page, 'Kit code', code)
    await page.key('Enter')
    await hasTitle(page, 'Home, from a backup')
    await shows(page, 'This backup is too full to restore')

    // A copy makes no codes, so it shows what they are made from.
    await page.click('[role=row] [role=gridcell]')
    await press(page, 'Show')
    await shows(page, SETUP_KEY)
    await shows(page, 'Setup key')

    await press(page, 'Tokens 1')
    await page.click('[role=row] [role=gridcell]')
    await press(page, 'Show')
    await shows(page, 'second pineapple')
    await press(page, 'Earlier versions')
    await shows(page, 'Earlier versions of Bank')
    await page.click('main li:nth-child(2) button')
    await shows(page, 'first pineapple')
    await press(page, 'Close')
    await press(page, 'Trash 1')
    await press(page, 'Thrown away')
    await press(page, 'Show')
    await shows(page, 'old pineapple')

    await press(page, 'Copy everything to a new vault')
    await shows(page, 'All entries of the backup go into a new vault')
    await press(page, 'Cancel')
    await hasTitle(page, 'Home, from a backup')
    await press(page, 'Copy everything to a new vault')
    await setPassword(page, NEW_PASSWORD)
    await press(page, 'Create vault')
    await hasTitle(page, 'Everything was copied')
    await press(page, 'Save a recovery kit')
    await hasTitle(page, 'Is it you?')
    await press(page, 'Cancel')
    await press(page, 'Not now')
    await shows(page, 'Shop')
  })

  it('never calls the password wrong after a newer version changed it', async () => {
    const core = await loadCore()
    const { vault } = core.createVault({
      password: toUtf8(PASSWORD),
      deviceName: 'Laptop',
      vaultName: 'Home',
      setting: 'lowMemory',
      kit: 'normal',
      clock: { storageMs: null, jumpedMs: 0n },
    })
    const key = vault.sessionKey()
    const { file } = withLaterPassword(core, vault.seal(null).file, key).seal(null)
    const profile = profileFolder()
    await prepare(profile, [], async page =>
      await (await testWorker(page)).eval((file, key) => workerModules.store.createFrom(file, key), file.toBase64(), key.toBase64()), version)
    const { page } = await start(profile)
    await unlockWith(page, PASSWORD)
    await shows(page, 'A newer version of y3p changed the master password of this vault')
    expect(await text(page)).not.toContain('Check the password')
  })
})
