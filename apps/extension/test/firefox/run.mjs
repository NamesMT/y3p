import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { once } from 'node:events'
import fs from 'node:fs'
import { createServer as createProxy, request } from 'node:http'
import { createServer } from 'node:https'
import os from 'node:os'
import path from 'node:path'
import process from 'node:process'
import { setTimeout as delay } from 'node:timers/promises'
import { startServer } from '@local/sync-lab/services'
import { LINK, pngOf } from '../codes.ts'
import { firefox, until } from './browser.mjs'

const password = 'invented words for a test'

function page({ evaluate }) {
  const run = (fn, ...args) => evaluate(`(${fn})(...${JSON.stringify(args)})`)
  const press = name => until(() => run((name) => {
    const button = [
      ...document.querySelectorAll('button'),
    ].find(b => b.checkVisibility() && !b.disabled && (b.ariaLabel ?? b.textContent).trim() === name)
    button?.click()
    return !!button
  }, name))
  const fill = (name, value) => until(() => run((name, value) => {
    const field = [
      ...document.querySelectorAll('label'),
    ].find(l => l.textContent.trim() === name)?.control
    if (!field)
      return false
    field.focus()
    field.value = value
    field.dispatchEvent(new Event('input', { bubbles: true }))
    return true
  }, name, value))
  const shows = text => until(() => run(text => document.body.textContent.includes(text), text))
  async function choose(file) {
    await run((name, bytes) => {
      const input = document.querySelector('input[type=file]')
      const transfer = new DataTransfer()
      transfer.items.add(new File([
        Uint8Array.fromBase64(bytes),
      ], name, {
        type: name.endsWith('.png')
          ? 'image/png'
          : 'application/octet-stream',
      }))
      input.files = transfer.files
      input.dispatchEvent(new Event('change'))
    }, path.basename(file), fs.readFileSync(file).toString('base64'))
  }
  const row = name => until(() => run(name => Array.from(document.querySelectorAll('[role=row]')).some(element => element.textContent.includes(name)), name))
  return { press, fill, shows, choose, row, run }
}

async function fillLogin({ evaluate }, host) {
  await evaluate(`chrome.tabs.create({url:'https://${host}'}).then(t=>window.shop=t.id)`)
  await until(() => evaluate('chrome.tabs.get(window.shop).then(t=>t.status==="complete")'))
  await evaluate('chrome.action.openPopup()')
  const popup = expression => evaluate(`(() => {
    const doc = chrome.extension.getViews({type:'popup'})[0]?.document
    return doc && (${expression})
  })()`)
  await until(() => popup('doc.body.textContent.includes("Shop")'))
  await popup(`doc.querySelector('[role=row] [role=gridcell]:last-child button').click()`)
  await until(() => evaluate(`chrome.scripting.executeScript({
    target: { tabId: window.shop },
    func: () => Array.from(document.querySelectorAll('input'), field => field.value).join(' '),
  }).then(r => r[0].result === 'alex invented password')`))
  await evaluate('chrome.extension.getViews({type:\'popup\'})[0]?.close()')
  await evaluate('chrome.tabs.remove(window.shop)')
}

// Only an item that is there can be changed.
async function addMenuItem(browser) {
  const { evaluate } = browser
  const { press } = page(browser)
  const hasItem = () => evaluate(`chrome.contextMenus.update('fill', {}).then(() => true, () => false)`)
  assert.equal(await hasItem(), false)
  await press('Settings')
  await press('Filling')
  await until(() => evaluate(`(() => {
    const label = [...document.querySelectorAll('label')].find(l => l.textContent.includes('Fill from the right-click menu'))
    label?.click()
    return !!label
  })()`))
  await until(hasItem)
}

// Leave no vault page to do the locking. Only the alarm can wake the event page.
async function lockAfterStop({ evaluate }) {
  await evaluate('location.replace(\'watch.html\')')
  await until(() => evaluate('location.pathname === \'/watch.html\''))
  const due = await evaluate(`(async () => {
    const area = chrome.storage.session
    const value = (await area.get('open-1'))['open-1']
    value.until = Date.now() + 8000
    await area.set({'open-1': value})
    return value.until
  })()`)
  await until(() => evaluate(`chrome.alarms.get("lock").then(a => a?.scheduledTime === ${due})`))
  await until(() => evaluate(`!chrome.extension.getViews().some(v => v.location.pathname.includes('background'))`))
  assert.ok(await evaluate(`chrome.storage.session.get('open-1').then(data => data['open-1']?.until === ${due} && Date.now() < ${due})`))
  await until(() => evaluate(`chrome.storage.session.get('open-1').then(data => !data['open-1'])`))
  assert.ok(Date.now() >= due)
  await evaluate('location.replace(\'vault.html\')')
  await until(() => evaluate('document.body.innerText.includes(\'Master password\')'))
}

/** Firefox requires a real click to request a permission, even one it has granted. */
async function click(browser, name) {
  const { send, context } = browser
  const [x, y] = JSON.parse(await until(() => page(browser).run((name) => {
    const button = Array.from(document.querySelectorAll('button')).find(b => b.checkVisibility() && !b.disabled && b.textContent.trim() === name)
    if (!button)
      return null
    button.scrollIntoView({ block: 'center' })
    const rect = button.getBoundingClientRect()
    return JSON.stringify([
      Math.round(rect.x + rect.width / 2),
      Math.round(rect.y + rect.height / 2),
    ])
  }, name)))
  await send('input.performActions', {
    context,
    actions: [
      {
        type: 'pointer',
        id: 'mouse',
        actions: [
          { type: 'pointerMove', x, y },
          { type: 'pointerDown', button: 0 },
          { type: 'pointerUp', button: 0 },
        ],
      },
    ],
  })
}

// As in `about:addons`, where each kind of data has its own switch. Firefox itself would let y3p go on.
async function stopSending(browser, server) {
  const { evaluate } = browser
  const { run, shows } = page(browser)
  const state = () => evaluate(`chrome.storage.session.get('sync-1').then(data => JSON.stringify(data['sync-1']?.state))`)
  await until(async () => await state() === '{"type":"synced"}')
  await evaluate(`chrome.permissions.remove({data_collection:['authenticationInfo']})`)
  assert.equal(await evaluate('chrome.permissions.getAll().then(all => all.data_collection.join())'), 'personallyIdentifyingInfo')
  // What was on its way when the user took it back
  await delay(500)
  const before = server.requests()
  await until(async () => {
    // A sync that was due anyway can be faster, and then the button is gone.
    await run(() => Array.from(document.querySelectorAll('button')).find(b => b.textContent.trim() === 'Sync now')?.click())
    return await state() === '{"type":"paused","why":"permission"}'
  })
  await shows('Firefox does not let y3p reach your storage')
  assert.equal(server.requests(), before)
  await click(browser, 'Allow access')
  await until(async () => await state() === '{"type":"synced"}')
  assert.ok(server.requests() > before)
}

/** Our server, and in front of it what counts the requests of one browser. */
async function counted({ address, invite }) {
  let requests = 0
  const between = createProxy((asked, answer) => {
    requests++
    const passed = request(address + asked.url, { method: asked.method, headers: asked.headers }, given =>
      given.pipe(answer.writeHead(given.statusCode, given.headers)))
    passed.on('error', () => answer.destroy())
    answer.on('close', () => passed.destroy())
    asked.pipe(passed)
  })
  between.listen(0, '127.0.0.1')
  await once(between, 'listening')
  return {
    address: `http://127.0.0.1:${between.address().port}`,
    invite,
    requests: () => requests,
    close() {
      between.close()
      between.closeAllConnections()
    },
  }
}

async function check(number, host, ownServer) {
  const server = await counted(ownServer)
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'y3p-firefox-'))
  let code, backup
  try {
    await firefox(number, folder, async (browser) => {
      const { evaluate } = browser
      const { press, fill, shows, choose, row } = page(browser)
      await press('Create a vault')
      await fill('Vault name', 'Personal')
      await fill('Master password', password)
      await fill('Confirm password', password)
      await press('Create vault')
      await press('Show my kit')
      await shows('I saved it')
      code = await evaluate(`[...document.querySelectorAll('main ol li')].map(li=>li.textContent.trim()).join('-')`)
      await press('I saved it')
      await shows('Group ')
      const group = await evaluate(`document.body.innerText.match(/Group (\\d) of 6/)[1]`)
      await fill(`Group ${group} of 6`, code.split('-')[group - 1])
      await press('Confirm')
      await press('Add a code')
      await press('Read a QR code')
      await press('Open a picture')
      const file = path.join(folder, 'qr.png')
      fs.writeFileSync(file, pngOf(LINK))
      await choose(file)
      await until(() => evaluate('document.querySelector("#entry-name")?.value.includes("Northwind")'))

      await press('Save')
      await row('Northwind')
      await evaluate('window.beforeReload=true;location.reload()')
      await until(() => evaluate('!window.beforeReload'))
      await row('Northwind')
      await press('Lock Personal')
      await fill('Master password', password)
      await press('Unlock')
      await row('Northwind')
      await evaluate(`[...document.querySelectorAll('nav button')].find(b=>b.textContent.includes('Passwords')).click()`)
      await press('Add a password')
      await fill('Name', 'Shop')
      await fill('Account', 'alex')
      await fill('Password', 'invented password')
      await fill('Website', `https://${host}`)
      await press('Save')
      await row('Shop')
      await fillLogin(browser, host)
      await addMenuItem(browser)
      await press('Back up now')
      await press('Export a backup')
      await press('Export encrypted backup')
      backup = path.join(folder, await until(() => fs.readdirSync(folder).find(file => file.endsWith('.y3p'))))
      await shows('Choose a file')
      await choose(backup)
      await shows('Backup saved')
      await press('Done')
      await lockAfterStop(browser)
    })
    await firefox(number, folder, async (browser) => {
      const { press, fill, shows, choose } = page(browser)
      const { evaluate } = browser
      await press('Restore a backup')
      await shows('Choose a file')
      await choose(backup)
      await fill('Kit code', code)
      await press('Open backup')
      await fill('New device name', 'Phone')
      await fill('Master password', password)
      await fill('Confirm password', password)
      await press('Restore this vault')
      await shows('Northwind')

      await press('Settings')
      await press('Sync')
      await press('Set up sync')
      await fill('Master password', password)
      await press('Continue')
      await shows('Sync this vault')
      assert.doesNotMatch(await evaluate('document.body.innerText'), /Google Drive|OneDrive/)
      await press('Continue')
      await fill('Address of the server', server.address)
      await fill('Invite', await server.invite())
      const maySend = () => evaluate(`chrome.permissions.contains({data_collection:['authenticationInfo','personallyIdentifyingInfo']})`)
      assert.equal(await maySend(), false)
      await click(browser, 'Connect')
      await shows('Connected')
      assert.equal(await maySend(), true)
      await press('Done')
      await stopSending(browser, server)
      process.stdout.write(`Firefox ${number} passed\n`)
    })
  }
  finally {
    server.close()
    fs.rmSync(folder, { recursive: true })
  }
}
void main()
async function main() {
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
    '1',
    '-keyout',
    '-',
    '-out',
    '-',
  ], {
    stdio: ['ignore', 'pipe', 'ignore'],
  })
  const site = createServer({ key: pem, cert: pem }, (req, res) => {
    res.setHeader('Content-Type', 'text/html')
    res.end('<form><input autocomplete="username"><input type="password" autocomplete="current-password"></form>')
  })
  site.listen(0, '127.0.0.1')
  await once(site, 'listening')
  const host = `127.0.0.1:${site.address().port}`
  const server = await startServer()
  try {
    for (const result of await Promise.allSettled([
      check(153, host, server),
      check(162, host, server),
    ])) {
      if (result.status === 'rejected')
        throw result.reason
    }
  }
  finally {
    site.close()
    await server.stop()
  }
}
