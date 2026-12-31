import type { Installation } from '@local/ui'
import type { Ref } from 'vue'
import { writeFileSync } from 'node:fs'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { expect, it, onTestFinished } from 'vitest'
import { chooseFile, closed, confirm, DIALOG, goToSettings, hasTitle, press, readKit, setPassword, show, shows, text } from './daily-help'
import { profileFolder } from './store-help'
import { add, openApp, PASSWORD } from './vault-help'

// The full page with the notices of the web app, in the test build. `apps/web` gives what stands for a browser here.

declare global {
  // eslint-disable-next-line vars-on-top
  var web: { installation: Ref<Installation>, waiting: Ref<boolean>, calls: string[], download: string }
}

const NOTICE = 'This browser can delete this vault.'

it('asks to keep a new vault, and says that the browser can delete it until a downloaded backup was checked', async () => {
  const browser = await launch({ extension: 'test', chrome: 'current' })
  onTestFinished(() => browser.close())
  const page = await browser.page('test.html')
  await expect.poll(() => page.eval(() => 'modules' in globalThis)).toBe(true)
  await page.eval(async () => {
    const { ref } = modules.vue
    const calls: string[] = []
    const installation = ref<Installation>('home')
    const waiting = ref(false)
    globalThis.web = {
      installation,
      waiting,
      calls,
      download: '',
    }
    await modules.startWeb({
      installation,
      waiting,
      install: () => void calls.push('install'),
      openHome: () => void calls.push('home'),
      async update() {
        calls.push('update')
        return 'refused'
      },
      async persist() {
        calls.push('persist')
        return true
      },
    })
    // As Firefox and Safari: only downloads
    delete window.showSaveFilePicker
    const { createObjectURL } = URL
    URL.createObjectURL = (file: Blob) => {
      void file.arrayBuffer().then(bytes => globalThis.web.download = new Uint8Array(bytes).toBase64())
      return createObjectURL(file)
    }
    HTMLAnchorElement.prototype.click = () => {}
  })
  const calls = () => page.eval(() => globalThis.web.calls)

  await shows(page, 'Install y3p first Choose Share → Add to Home Screen')
  await shows(page, 'Was a vault here? The browser may have deleted it.')
  await page.eval(() => void (globalThis.web.installation.value = 'prompt'))
  await press(page, 'Home page (More info)')
  await press(page, 'Install as PWA')
  expect(await calls()).toEqual(['home', 'install'])
  await page.eval(() => void globalThis.web.calls.splice(0))
  await press(page, 'Create a vault')
  await setPassword(page, PASSWORD)
  await press(page, 'Create vault')
  await press(page, 'Show my kit')
  await confirm(page, await readKit(page))
  expect(await calls()).toEqual(['persist'])

  // The notice says it once, and not beside the pages that say it themselves.
  await shows(page, NOTICE)
  expect(await text(page)).not.toContain('Not backed up')
  await press(page, 'Set up sync')
  await expect.poll(() => text(page)).not.toContain(NOTICE)
  await press(page, 'Cancel')
  await shows(page, NOTICE)
  await goToSettings(page, 'Backup and recovery')
  await shows(page, 'Personal is not backed up')
  expect(await text(page)).not.toContain(NOTICE)
  await press(page, 'Look')
  await shows(page, NOTICE)
  await press(page, 'Install y3p')
  expect(await calls()).toEqual(['persist', 'install'])

  const app = await openApp(browser)
  await app.eval(async (id, password) => {
    await vaults.openEntry(1, id, {
      password: modules.toUtf8(password),
    })
    await vaults.run(1, 'lockEntry', id)
    await vaults.closeEntry(1, id)
  }, await add(app, 1, 'GitHub'), PASSWORD)
  await show(page, 'Codes', 'GitHub')
  await press(page, 'Earlier versions')
  await expect.poll(() => page.eval(selector => !!document.activeElement?.closest(selector), DIALOG)).toBe(true)
  await page.type(PASSWORD)
  await page.key('Enter')
  await closed(page)
  await shows(page, 'Earlier versions of', 'main')
  await press(page, 'Export a backup')
  await hasTitle(page, 'Export an encrypted backup')
  await shows(page, 'Afterwards, choose the file once more')
  await press(page, 'Export encrypted backup')
  await hasTitle(page, 'Now choose the file once more')
  await expect.poll(() => page.eval(() => globalThis.web.download)).not.toBe('')
  const bytes = Uint8Array.fromBase64(await page.eval(() => globalThis.web.download))
  const folder = profileFolder()
  const [half, whole] = ['half.y3p', 'whole.y3p'].map(name => path.join(folder, name)) as [string, string]
  writeFileSync(half, bytes.subarray(0, -100))
  writeFileSync(whole, bytes)
  await chooseFile(page, half)
  await shows(page, 'This is not a backup yet')
  await press(page, 'Not now')
  await shows(page, NOTICE)
  // The versions behind that page would have kept the key of the entry.
  await press(page, 'Earlier versions')
  await shows(page, 'has the extra lock', DIALOG)
  await page.key('Escape')
  await closed(page)

  await press(page, 'Export a backup')
  await page.eval(() => void (globalThis.web.download = ''))
  await press(page, 'Export encrypted backup')
  await hasTitle(page, 'Now choose the file once more')
  await expect.poll(() => page.eval(() => globalThis.web.download)).not.toBe('')
  writeFileSync(whole, Uint8Array.fromBase64(await page.eval(() => globalThis.web.download)))
  await chooseFile(page, whole)
  await hasTitle(page, 'Backup saved')
  await press(page, 'Done')
  await shows(page, 'Last backup')
  expect(await text(page)).not.toContain(NOTICE)

  await page.eval(() => void (globalThis.web.waiting.value = true))
  await shows(page, 'A new version of y3p is ready.')
  await press(page, 'Update')
  await shows(page, 'Close the other tabs of y3p, and then try again.')
}, 120_000)
