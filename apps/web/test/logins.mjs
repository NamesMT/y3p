import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { chromium } from 'playwright'
import { runnerImport } from 'vite'
import { startSite } from './server.mjs'

// Sync with Google Drive and OneDrive in the built app, and how long a login lasts there. Only in Chromium, which can take
// small ones of ours for Google and Microsoft.

const PASSWORD = 'invented words for a test'
const pem = execFileSync('openssl', [
  'req',
  '-x509',
  '-newkey',
  'ec',
  '-pkeyopt',
  'ec_paramgen_curve:prime256v1',
  '-nodes',
  '-subj',
  '/CN=localhost',
  '-days',
  '2',
  '-keyout',
  '-',
  '-out',
  '-',
], {
  encoding: 'utf8',
  stdio: ['ignore', 'pipe', 'ignore'],
})

const load = async name => (await runnerImport(`@local/sync-lab/${name}`, { configFile: false })).module

/** All that is saved beside the vaults, as text. */
async function savedValues() {
  const answer = request => new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
  const db = await answer(indexedDB.open('y3p-values'))
  const store = db.transaction('values').objectStore('values')
  const [names, values] = await Promise.all([
    answer(store.getAllKeys()),
    answer(store.getAll()),
  ])
  db.close()
  return {
    names,
    text: values.map(value => value instanceof Uint8Array
      ? new TextDecoder().decode(value)
      : JSON.stringify(value)).join('\n'),
  }
}

async function check(cloud, Fake) {
  const fake = await Fake.start({ key: pem, cert: pem })
  const site = await startSite('localhost')
  // A build has the real ids only when it is released.
  let clients = 0
  for (const [name, body] of site.files) {
    if (name.startsWith('/assets/') && name.endsWith('.js')) {
      site.files.set(name, body.toString().replace(/clients:\{googleDrive:[^,}]*,oneDrive:[^,}]*\}/, () => {
        clients++
        return 'clients:{googleDrive:"invented",oneDrive:"invented"}'
      }))
    }
  }
  assert.equal(clients, 1)
  site.release()
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'y3p-logins-'))
  const open = async () => {
    const context = await chromium.launchPersistentContext(folder, { args: fake.args })
    context.setDefaultTimeout(10_000)
    return context
  }
  let step = 'connect'
  let context = await open()
  let page = await context.newPage()
  try {
    const press = name => page.getByRole('button', { name, exact: true }).first().click()
    const type = (name, text) => page.getByRole('textbox', { name, exact: true }).fill(text)
    const title = name => page.getByRole('heading', { name }).first().waitFor()
    const prove = async () => {
      await title('Is it you?')
      await type('Master password', PASSWORD)
      await press('Continue')
    }
    const goToSync = async () => {
      await press('Settings')
      await press('Sync')
    }
    const unlock = async () => {
      await type('Master password', PASSWORD)
      await page.keyboard.press('Enter')
      await page.getByRole('button', { name: 'Add a code', exact: true }).first().waitFor()
    }
    const writes = () => fake.requests.filter(({ method, path }) => method === 'PATCH' || (method === 'PUT' && path.includes('approot'))).length
    const until = async (done) => {
      for (let tries = 0; !done(); tries++) {
        assert(tries < 300, 'nothing happened in 15 seconds')
        await page.waitForTimeout(50)
      }
    }
    /** An entry that arrives in the storage. */
    const add = async (name) => {
      const before = writes()
      await press('Add a code')
      await type('Name', name)
      await type('Setup key', 'A4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYH')
      await press('Save')
      await page.getByRole('row', { name }).waitFor()
      await until(() => writes() > before)
    }

    await page.goto(site.origin)
    await press('Create a vault')
    await type('Vault name', 'Personal')
    await type('Master password', PASSWORD)
    await type('Confirm password', PASSWORD)
    await press('Create vault')
    await press('Show my kit')
    await title(/^Recovery kit /)
    const code = (await page.locator('main ol li').allTextContents()).map(group => group.trim())
    await press('I saved it')
    const [, group] = /Group (\d) of 6/.exec(await page.getByText(/Group \d of 6/).first().textContent())
    await type(`Group ${group} of 6`, code[group - 1])
    await press('Confirm')
    await goToSync()
    await press('Set up sync')
    await prove()
    await page.locator('label', { hasText: cloud }).click()
    await press('Continue')
    await press(`Connect ${cloud}`)
    await title('Connected')
    await press('Done')
    await page.getByRole('navigation').getByRole('button', { name: /^Codes/ }).click()
    await add('First')
    const visits = fake.visits.length

    step = 'the login is saved, and nobody can read it'
    await page.waitForFunction(async () => (await indexedDB.databases()).some(({ name }) => name === 'y3p-values'))
    const saved = await page.evaluate(savedValues)
    assert(saved.names.includes('login-1'), String(saved.names))
    assert(!/token-\d|renewal-\d/.test(saved.text))

    step = 'after a lock'
    await press('Lock Personal')
    await unlock()
    await add('Second')

    step = 'after a reload'
    await page.reload()
    await unlock()
    await add('Third')

    step = 'after a new start of the browser'
    await context.close()
    context = await open()
    page = await context.newPage()
    await page.goto(site.origin)
    await unlock()
    await add('Fourth')
    assert.equal(fake.visits.length, visits)

    step = 'the login has ended'
    fake.endLogins()
    if (cloud === 'OneDrive') {
      await add('Fifth')
      await page.reload()
      await unlock()
      await add('Sixth')
      assert.equal(fake.visits.length, visits)
      fake.endLogins()
      fake.renewals.clear()
    }
    const paused = () => page.getByText('Sync is paused').first().waitFor()
    await page.reload()
    await unlock()
    // The service refuses the login only now.
    await paused()
    assert.equal(fake.visits.length, visits)

    step = 'unlocking renews it'
    await page.reload()
    await unlock()
    await add('Seventh')
    assert.equal(fake.visits.length, visits + 1)
    assert.equal(fake.visits.at(-1).searchParams.get('prompt'), 'none')
    assert.equal(fake.visits.at(-1).searchParams.get('login_hint'), 'ana@mail.example')

    step = 'it opens no window again and again'
    fake.person = 'asks'
    fake.endLogins()
    fake.renewals?.clear()
    await page.reload()
    await unlock()
    await paused()
    for (let times = 0; times < 2; times++) {
      await page.reload()
      await unlock()
      await paused()
      await until(() => fake.visits.length === visits + 2)
      await page.waitForTimeout(500)
    }
    assert.equal(fake.visits.length, visits + 2)
    assert.equal(context.pages().filter(other => other.url().startsWith(site.origin)).length, 1)
    await goToSync()
    await press('Sign in')
    await until(() => fake.visits.length === visits + 3)
    await page.getByText('Synced just now').first().waitFor()

    step = 'stopping sync deletes the login'
    await press('Stop syncing')
    await title('Stop syncing')
    await press('Stop syncing')
    await page.getByRole('button', { name: 'Set up sync' }).waitFor()
    for (let tries = 0; (await page.evaluate(savedValues)).names.includes('login-1'); tries++) {
      assert(tries < 50)
      await page.waitForTimeout(50)
    }
  }
  catch (error) {
    console.error(`${cloud}, ${step}:`, (await page.locator('body').textContent().catch(() => '')).slice(0, 1500))
    throw error
  }
  finally {
    await context.close()
    site.close()
    await fake.stop()
    fs.rmSync(folder, { recursive: true, force: true })
  }
}

void run()
async function run() {
  const { FakeDrive } = await load('fake-drive')
  const { FakeOneDrive } = await load('fake-onedrive')
  await Promise.all([
    check('Google Drive', FakeDrive),
    check('OneDrive', FakeOneDrive),
  ])
}
