import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import process from 'node:process'
import * as playwright from 'playwright'
import { startSite, waitForVersion } from './server.mjs'

// The built app as a person uses it, in each browser. What it does to the vaults has its tests in `apps/extension`.

const PASSWORD = 'invented words for a test'
const SECRET = 'an invented secret'
const MINUTES = 60_000

/** For the page: hidden or not, as if the user had gone to another tab. `later`: by so many milliseconds. */
function look(state, later = 0) {
  const now = Date.now.bind(Date)
  Date.now = () => now() + later
  Object.defineProperty(document, 'visibilityState', { configurable: true, value: state })
  document.dispatchEvent(new Event('visibilitychange'))
}

/** For the import worker, before its own code: whether it reaches anything. */
async function probe() {
  const results = await Promise.allSettled([
    fetch('/probe'),
    Promise.resolve().then(() => indexedDB.databases()),
    Promise.resolve().then(() => navigator.storage.getDirectory()),
  ])
  postMessage({
    reached: results.map(({ status }) => status === 'fulfilled'),
  })
}

/** For the page: keeps that answer in `reached`, and away from the app. */
function hearProbe() {
  window.Worker = class extends Worker {
    constructor(...args) {
      super(...args)
      this.isProbed = Promise.withResolvers()
      if (args[1].name !== 'import')
        this.isProbed.resolve()
      this.addEventListener('message', (event) => {
        if (event.data.reached) {
          window.reached = event.data.reached
          event.stopImmediatePropagation()
          this.isProbed.resolve()
        }
      })
    }

    // The app ends it as soon as it has read the file.
    terminate() {
      void this.isProbed.promise.then(() => super.terminate())
    }
  }
}

void run()
async function run() {
  for (const name of process.argv.slice(2)) {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'y3p-web-'))
    const site = await startSite(name === 'chromium'
      // A passkey needs a name.
      ? 'localhost'
      : undefined)
    site.files.set(site.reader, `(${probe})()\n${site.files.get(site.reader)}`)
    site.release()
    // With a folder: WebKit has no private file storage without one.
    const open = (profile, options) => playwright[name].launchPersistentContext(path.join(folder, profile), { acceptDownloads: true, ...options })
    let context = await open('first')
    const errors = []
    let step = 'start'
    function listen(context) {
      context.setDefaultTimeout(8000)
      // WebKit says of every page that it is not isolated from other origins, which only `SharedArrayBuffer` needs,
      // and that it does not know what Chrome and Firefox do when the keyboard of a phone opens.
      // Playwright's own part of Firefox complains if a worker ends while it still loads, and Firefox itself if a page
      // is loaded again while it still loads a module. If one is really missing, the next step fails.
      const expected = name === 'firefox'
        ? /cross-origin isolated|"interactive-widget" not recognized|"NS_BINDING_ABORTED: " \{file: "chrome:\/\/juggler\/|Loading failed for the module|error loading dynamically imported module/
        : /cross-origin isolated|"interactive-widget" not recognized/
      function note(text) {
        if (!expected.test(text))
          errors.push(`${step}: ${text}`)
      }
      context.on('weberror', error => note(error.error().message))
      context.on('console', message => ['error', 'warning'].includes(message.type()) && note(message.text()))
    }
    let page
    try {
      listen(context)
      const press = (name, on = page) => on.getByRole('button', { name, exact: true }).first().click()
      const field = (name, on = page) => on.getByRole('textbox', { name, exact: true })
      const type = (name, text, on = page) => field(name, on).fill(text)
      const kind = (name, on = page) => on.getByRole('navigation').getByRole('button', { name }).click()
      const unlock = async (on = page) => {
        await type('Master password', PASSWORD, on)
        await on.keyboard.press('Enter')
        await on.getByRole('row').first().waitFor()
      }
      async function choose(button, file) {
        const [chooser] = await Promise.all([
          page.waitForEvent('filechooser'),
          press(button),
        ])
        await chooser.setFiles(file)
      }
      const isLocked = on => field('Master password', on).waitFor()

      step = 'make a vault with a kit'
      page = await context.newPage()
      await page.addInitScript(hearProbe)
      await page.goto(site.origin)
      // In Safari, the first advice is to install the app.
      await press(name === 'webkit'
        ? 'Create a vault without installing'
        : 'Create a vault')
      await type('Vault name', 'Personal')
      await type('Master password', PASSWORD)
      await type('Confirm password', PASSWORD)
      await press('Create vault')
      await page.getByRole('heading', { name: 'Choose a recovery kit' }).waitFor()
      await press('Show my kit')
      await page.getByRole('heading', { name: /^Recovery kit / }).waitFor()
      const code = (await page.locator('main ol li').allTextContents()).map(group => group.trim())
      await press('I saved it')
      const [, group] = /Group (\d) of 6/.exec(await page.getByText(/Group \d of 6/).first().textContent())
      await type(`Group ${group} of 6`, code[group - 1])
      await press('Confirm')

      step = 'add a code and a password'
      await press('Add a code')
      await type('Name', 'GitHub')
      await type('Setup key', 'A4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYH')
      await press('Save')
      await page.getByRole('row', { name: /GitHub/ }).waitFor()
      await kind(/^Passwords/)
      await press('Add a password')
      await type('Name', 'Shop')
      await type('Password', SECRET)
      await press('Save')
      await page.getByRole('row', { name: /Shop/ }).waitFor()

      step = 'nothing is written that opens the vault'
      const written = await page.evaluate(async () => JSON.stringify([
        { ...localStorage },
        { ...sessionStorage },
      ]))
      assert.equal(written, '[{},{}]')

      step = 'a reload locks'
      await page.reload()
      await isLocked(page)
      await unlock()
      await kind(/^Passwords/)
      await page.getByRole('row', { name: /Shop/ }).getByRole('button').first().click()
      await page.getByRole('article').getByRole('button', { name: /^Show/ }).first().click()
      await page.getByText(SECRET).waitFor()

      step = 'copy, and clear it'
      if (name === 'chromium')
        await context.grantPermissions(['clipboard-read', 'clipboard-write'])
      await page.getByRole('article').getByRole('button', { name: /^Copy/ }).first().click()
      await page.getByText('Password copied.').first().waitFor()

      // Only Chromium can pretend to have a fingerprint reader.
      if (name === 'chromium') {
        step = 'unlock with a fingerprint'
        const devtools = await context.newCDPSession(page)
        await devtools.send('WebAuthn.enable')
        const { authenticatorId } = await devtools.send('WebAuthn.addVirtualAuthenticator', {
          options: {
            protocol: 'ctap2',
            ctap2Version: 'ctap2_1',
            transport: 'internal',
            hasResidentKey: true,
            hasUserVerification: true,
            isUserVerified: true,
            hasPrf: true,
            automaticPresenceSimulation: true,
          },
        })
        const passkeys = async () => (await devtools.send('WebAuthn.getCredentials', { authenticatorId })).credentials.length
        const passkey = page.getByRole('switch', { name: /^Unlock with biometrics\/passkey/ })
        await press('Settings')
        await press('Unlocking')
        await passkey.click()
        await type('Master password', PASSWORD)
        await press('Continue')
        await press('Turn on')
        await page.locator('[role=switch][aria-checked=true]').first().waitFor()
        assert.equal(await passkeys(), 1)
        await kind(/^Codes/)
        await page.reload()
        await press('Unlock with biometrics/passkey')
        await page.getByRole('row').first().waitFor()
        await press('Settings')
        await press('Unlocking')
        await passkey.click()
        await page.waitForFunction(() => document.querySelector('main [role=switch]').ariaChecked === 'false')
        // Its reader hears that it is of no use any more.
        while (await passkeys())
          await page.waitForTimeout(50)
        await devtools.send('WebAuthn.disable')
        await devtools.detach()
        await kind(/^Codes/)
      }

      step = 'another tab asks for itself, and locks both'
      const other = await context.newPage()
      await other.goto(site.origin)
      await isLocked(other)
      await unlock(other)
      await page.evaluate(() => void (window.planted = true))
      await press('Lock Personal', other)
      await isLocked(other)
      await isLocked(page)
      await page.waitForFunction(() => !('planted' in window) && document.readyState === 'complete')
      await isLocked(page)

      step = 'a lock in another tab keeps an open form'
      await unlock()
      await kind(/^Codes/)
      await press('Add a code')
      await unlock(other)
      await type('Name', 'Open in one tab')
      await press('Lock Personal', other)
      await isLocked(page)
      await unlock()
      await page.getByText('Open in one tab').first().waitFor()
      await page.getByRole('button', { name: /^Discard/ }).first().click()
      await page.getByRole('alertdialog').getByRole('button', { name: /^Discard/ }).click()
      await press('Lock Personal')
      await isLocked(other)

      step = 'a tab that slept sees it before it shows anything'
      await other.close()
      const asleep = await context.newPage()
      await asleep.addInitScript(() => {
        window.BroadcastChannel = class extends BroadcastChannel {
          get onmessage() {
            return null
          }

          set onmessage(_) {}
        }
      })
      await asleep.goto(site.origin)
      await unlock(asleep)
      await unlock()
      await press('Lock Personal')
      await isLocked(page)
      await asleep.waitForTimeout(300)
      assert.equal(await asleep.getByRole('row').count() > 0, true)
      const rows = await asleep.evaluate(`(async () => {
        (${look})('visible')
        // Before the next frame
        await Promise.resolve().then(() => {})
        await Promise.resolve()
        return document.querySelectorAll('[role=row]').length
      })()`)
      assert.equal(rows, 0)
      await asleep.close()

      step = 'a computer that slept, and a page that the user leaves'
      await unlock()
      await page.evaluate(`(${look})('visible', ${6 * MINUTES})`)
      await isLocked(page)
      await unlock()
      // A browser can keep the page for its back button.
      await page.evaluate(() => dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true })))
      await isLocked(page)

      step = 'the time of a vault is over, and then the clock goes back'
      await unlock()
      for (let minutes = 0; minutes < 32; minutes += 4)
        await page.evaluate(`(${look})('visible', ${4 * MINUTES})`)
      await isLocked(page)
      await page.evaluate(`(${look})('visible', ${-4 * MINUTES})`)
      await page.waitForTimeout(500)
      await isLocked(page)

      step = 'a hidden tab keeps a form, and locks after 5 minutes'
      await unlock()
      await kind(/^Codes/)
      await press('Add a code')
      await type('Name', 'Not saved yet')
      await page.evaluate(`(${look})('hidden')`)
      await page.waitForTimeout(500)
      // Its timers stood still.
      await page.evaluate(`(${look})('visible', ${4 * MINUTES})`)
      assert.equal(await field('Name').inputValue(), 'Not saved yet')
      await page.evaluate(`(${look})('hidden')`)
      await page.evaluate(`(${look})('visible', ${6 * MINUTES})`)
      assert.equal(await field('Name').count(), 0)
      await isLocked(page)
      await page.reload()
      await unlock()
      await page.getByText('Not saved yet').first().waitFor()
      await page.getByRole('button', { name: /^Discard/ }).first().click()
      await page.getByRole('alertdialog').getByRole('button', { name: /^Discard/ }).click()

      step = 'import a file'
      const file = path.join(folder, 'passwords.csv')
      fs.writeFileSync(file, 'name,url,username,password\nNorthwind,https://northwind.example/,alex,invented one\nContoso,https://contoso.example/,sam,invented two\n')
      await press('Import')
      await page.getByRole('button', { name: /^Passwords \(CSV\)/ }).click()
      await choose('Open the file', file)
      await press('Import 2 entries')
      await press('Open passwords')
      await page.getByRole('row', { name: /Contoso/ }).waitFor()
      const [network, database, files] = await page.waitForFunction(() => window.reached).then(found => found.jsonValue())
      assert.equal(network, false)
      assert(!site.requests.includes('/probe'))
      // Only Chrome gives it an origin of its own: `sandbox` of the policy does nothing for a worker elsewhere.
      if (name === 'chromium')
        assert.deepEqual([database, files], [false, false])

      step = 'start without the network'
      await page.evaluate(() => navigator.serviceWorker.ready.then(() => {}))
      await page.reload()
      await page.waitForFunction(() => !!navigator.serviceWorker.controller)
      // Leaving a page that still loads its modules is an error in WebKit.
      await page.locator('input[type=password]').first().waitFor()
      await page.waitForLoadState('networkidle')
      site.offline = true
      await page.goto(site.origin)
      await unlock()
      await kind(/^Passwords/)
      await page.getByRole('row', { name: /Northwind/ }).waitFor()
      site.offline = false

      step = 'an update keeps an open form'
      site.files.set('/', String(site.files.get('/')).replace('<title>y3p', '<title>next'))
      site.release()
      await page.evaluate(waitForVersion)
      await press('Add a password')
      await type('Name', 'Typed just now')
      await press('Update')
      await page.waitForFunction(() => document.title.startsWith('next') || document.querySelector('input[type=password]'))
      await unlock()
      await page.getByText('Typed just now').first().waitFor()

      step = 'export'
      // Playwright cannot answer the dialog of Chrome.
      await page.evaluate(() => {
        window.showSaveFilePicker = undefined
      })
      await press('Export a backup')
      const [download] = await Promise.all([
        page.waitForEvent('download'),
        press('Export encrypted backup'),
      ])
      const backup = path.join(folder, download.suggestedFilename())
      await download.saveAs(backup)
      await choose('Choose a file', backup)
      await page.getByRole('heading', { name: 'Backup saved' }).waitFor()
      await press('Done')
      await page.getByText('This browser can delete this vault.').waitFor({ state: 'hidden' })
      await context.close()

      step = 'restore in another browser'
      context = await open('second')
      listen(context)
      page = await context.newPage()
      await page.goto(site.origin)
      await press('Restore a backup')
      await choose('Choose a file', backup)
      await type('Kit code', code.join('-'))
      await press('Open backup')
      await type('New device name', 'Phone')
      await type('Master password', PASSWORD)
      await type('Confirm password', PASSWORD)
      await press('Restore this vault')
      await kind(/^Passwords/)
      await page.getByRole('row', { name: /Shop/ }).waitFor()
      assert.deepEqual(errors.filter(text => !text.includes('/probe')), [])
      process.stdout.write(`${name} passed\n`)
    }
    catch (error) {
      const picture = path.join(os.tmpdir(), `y3p-web-${name}.png`)
      await page?.screenshot({ path: picture }).catch(() => {})
      process.stderr.write(`${name}, ${step}: see ${picture}\n${errors.join('\n')}\n${await page?.locator('#app').textContent().catch(() => '')}\n`)
      throw error
    }
    finally {
      site.close()
      await context.close()
      fs.rmSync(folder, { recursive: true, force: true })
    }
  }
}
