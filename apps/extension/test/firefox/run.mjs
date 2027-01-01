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
import { startLab } from '@local/passkey-lab'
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

async function clickAt(send, context, x, y) {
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

/** Firefox requires a real click to request a permission, even one it has granted. */
async function click(browser, name) {
  const { send, context } = browser
  const [x, y] = JSON.parse(await until(() => page(browser).run((name) => {
    const button = Array.from(document.querySelectorAll('button')).find(b => b.checkVisibility() && !b.disabled
      && (document.getElementById(b.getAttribute('aria-labelledby')) ?? b).textContent.trim() === name)
    if (!button)
      return null
    button.scrollIntoView({ block: 'center' })
    const rect = button.getBoundingClientRect()
    return JSON.stringify([
      Math.round(rect.x + rect.width / 2),
      Math.round(rect.y + rect.height / 2),
    ])
  }, name)))
  await clickAt(send, context, x, y)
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

/** Passkeys of websites, on the page that is open: how y3p gets a request, and what the browser gets. */
async function catchRequests(browser, address) {
  const { evaluate, send } = browser
  const { context } = await send('browsingContext.create', { type: 'tab' })
  await send('browsingContext.navigate', { context, url: address, wait: 'complete' })
  const tab = await evaluate(`chrome.tabs.query({url:'http://localhost/*'}).then(([tab]) => tab.id)`)
  async function run(expression) {
    const { result, exceptionDetails } = await send('script.evaluate', {
      target: { context },
      expression: `Promise.resolve(${expression}).then(JSON.stringify)`,
      awaitPromise: true,
      userActivation: true,
    })
    if (exceptionDetails)
      throw new Error(exceptionDetails.text)
    return result.value && JSON.parse(result.value)
  }
  const ask = (type, more = '') => run(`void ask('${type}', {${more}})`)
  const ends = async result => assert.deepEqual(await until(() => run('last')), result)
  const calls = () => evaluate(`chrome.storage.session.get(null).then(all => JSON.stringify(Object.entries(all).filter(([name]) => name.startsWith('site-call-')).map(([, call]) => call)))`).then(JSON.parse)
  // A slow computer gives the request to the browser after a second. Then the page asks again.
  const caught = () => until(async () => {
    await ask('create')
    return await until(async () => (await calls())[0] ?? (await run('last') && 'browser')) !== 'browser' && (await calls())[0]
  })
  const window = () => evaluate(`chrome.windows.getAll({windowTypes:['popup']}).then(([it]) => it?.id ?? 0)`)
  // After a simulated answer the extension can close the window first.
  async function close(id) {
    const number = id ?? await until(window)
    try {
      await evaluate(`chrome.windows.remove(${number}).then(() => 1)`)
    }
    catch (error) {
      if (!id || !String(error).includes('Invalid window ID') || await window() !== 0)
        throw error
    }
  }
  const answer = ({ id, asker }, answer) => evaluate(`chrome.tabs.sendMessage(${asker.tabId}, ${JSON.stringify({ sitePasskeys: 'answer', id, answer })}, {documentId:'${asker.documentId}'})`)

  // Without the click, the page has the function of Firefox.
  assert.equal(await run('isNative()'), true)
  const press = async () => {
    await evaluate(`chrome.runtime.sendMessage({press:${tab}}).catch(() => {}).then(() => 1)`)
    await until(async () => !await run('isNative()'))
    await evaluate(`chrome.extension.getViews({type:'popup'})[0]?.close()`)
  }
  await press()
  assert.equal(await run('frames[0].navigator.credentials.get.toString().includes("get()")'), true)
  assert.equal(await run('PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()'), true)

  const call = await caught()
  assert.equal(call.asker.origin, new URL(address).origin)
  assert.equal(call.call.challenge, 'BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc')
  const callWindow = await until(window)
  assert.equal(await answer(call, {
    type: 'credential',
    json: {
      id: 'AQID',
      rawId: 'AQID',
      type: 'public-key',
      clientExtensionResults: {},
      response: {
        clientDataJSON: 'e30',
        attestationObject: 'oA',
        authenticatorData: 'AAAA',
        publicKey: 'AQ',
        publicKeyAlgorithm: -7,
        transports: ['internal'],
      },
    },
  }), true)
  await ends({ id: 'AQID', bytes: 3, isReal: true })
  await evaluate(`chrome.storage.session.remove('site-call-${call.id}').then(() => 1)`)
  await close(callWindow)

  // The window is closed.
  await caught()
  await close()
  await ends({ error: 'NotAllowedError' })
  // Also if that happens while it still opens. The next request shows that nothing waits for it.
  await evaluate(`chrome.windows.onCreated.addListener(globalThis.closeAtOnce = ({ id }) => void chrome.windows.remove(id))`)
  await ask('create')
  await ends({ error: 'NotAllowedError' })
  await evaluate(`chrome.windows.onCreated.removeListener(globalThis.closeAtOnce)`)

  // The browser goes on, without another click. Its reader is only pretended.
  const { contexts: [{ context: firefox }] } = await send('browsingContext.getTree', { 'moz:scope': 'chrome' })
  await send('script.evaluate', {
    target: { context: firefox },
    expression: `Cc['@mozilla.org/webauthn/service;1'].getService(Ci.nsIWebAuthnService).addVirtualAuthenticator('ctap2_1', 'internal', true, true, true, true)`,
    awaitPromise: true,
  })
  const left = await caught()
  const leftWindow = await until(window)
  assert.equal(await answer(left, { type: 'browser' }), true)
  await evaluate(`chrome.storage.session.remove('site-call-${left.id}').then(() => 1)`)
  await close(leftWindow)
  const { id, isReal } = await until(() => run('last'))
  assert.ok(isReal && id.length > 20)
  // Nothing in y3p fits.
  await ask('get', `allowCredentials: [{ type: 'public-key', id: Uint8Array.fromBase64('${id}', { alphabet: 'base64url' }) }]`)
  assert.equal((await until(() => run('last'))).id, id)
  assert.equal(await window(), 0)

  // After a reload, y3p has no part in the page any more.
  await send('browsingContext.reload', { context, wait: 'complete' })
  assert.equal(await run('isNative()'), true)

  const lab = await startLab({ host: 'localhost', secure: false })
  try {
    await send('browsingContext.navigate', {
      context,
      url: lab.url('/strict'),
      wait: 'complete',
    })
    await evaluate('chrome.action.openPopup()')
    await until(() => run('!navigator.credentials.get.toString().includes("get()")'))
    await evaluate(`chrome.extension.getViews({type:'popup'})[0]?.close()`)
    await usePasskey(browser, context, run, lab)
  }
  finally {
    await lab.close()
  }
  await send('browsingContext.close', { context })
}

/** The lab requires user verification for both requests. While the vault is open, the click is enough. */
async function usePasskey(browser, context, run, lab) {
  const { send } = browser
  async function answer(button, choice) {
    await send('browsingContext.activate', { context })
    // A real click: what `run` pretends can be over before the page asks.
    const [x, y] = await run(`(({ x, y, width, height }) => [Math.round(x + width / 2), Math.round(y + height / 2)])(document.getElementById('${button}').getBoundingClientRect())`)
    await clickAt(send, context, x, y)
    const approval = await until(async () => (await send('browsingContext.getTree')).contexts.find(c => c.url.includes('/passkey.html#')))
    const prompt = page({
      evaluate: expression => browser.evaluate(expression, approval.context),
    })
    await prompt.shows('localhost')
    // The window ignores clicks for its first 500 ms.
    await delay(600)
    await prompt.press(choice)
    const result = await until(() => run('lab.results.shift()'))
    await until(async () => !(await send('browsingContext.getTree')).contexts.some(c => c.context === approval.context))
    return result
  }
  const created = await answer('register', 'Create passkey')
  assert.equal(created.verdict?.verified, true, JSON.stringify(created.verdict ?? created.error))
  const vault = page(browser)
  await vault.press('Lock Personal')
  await vault.fill('Master password', password)
  await vault.press('Unlock')
  await vault.row('Shop')
  assert.equal((await answer('sign-in', 'Cancel')).error, 'NotAllowedError')
  const signed = await answer('sign-in', 'Sign in')
  assert.equal(signed.verdict?.verified, true, JSON.stringify(signed.verdict ?? signed.error))
  assert.equal(signed.json.id, created.json.id)
  assert.deepEqual(lab.answers.map(a => [a.kind, a.userVerified]), [
    ['registration', true],
    ['authentication', true],
  ])
}

/** With access to all websites: a bar in the page asks, and its button opens the popup with what was typed. */
async function saveLogin(browser, address) {
  const { send, evaluate } = browser
  const everywhere = 'Enable always-on site access'
  const runs = () => evaluate(`chrome.scripting.getRegisteredContentScripts().then(all => all.some(({ id }) => id === 'save-login'))`)
  await click(browser, everywhere)
  await until(runs)
  const { context } = await send('browsingContext.create', { type: 'tab' })
  await send('browsingContext.navigate', { context, url: `${address}login`, wait: 'complete' })
  const site = {
    ...browser,
    context,
    evaluate: expression => evaluate(expression, context),
  }
  const type = text => send('input.performActions', {
    context,
    actions: [
      {
        type: 'key',
        id: 'keys',
        actions: Array.from(text).flatMap(value => [
          { type: 'keyDown', value },
          { type: 'keyUp', value },
        ]),
      },
    ],
  })
  await until(() => site.evaluate('document.hasFocus()'))
  await site.evaluate(`document.querySelector('input').focus()`)
  // Tab and Enter
  await type('sam\uE004invented second\uE007')
  // Its text comes last and moves the buttons.
  const bar = await until(() => site.evaluate(`(() => {
    const box = location.pathname === '/in' && document.querySelector('html > div')?.getBoundingClientRect()
    return box && box.height > 90 && JSON.stringify([Math.round(box.left) + 36, Math.round(box.bottom) - 32])
  })()`))
  await clickAt(send, context, ...JSON.parse(bar))
  const popup = expression => evaluate(`(() => {
    const doc = chrome.extension.getViews({type:'popup'})[0]?.document
    return doc && (${expression})
  })()`)
  await until(() => popup(`doc.querySelector('#entry-secret')?.value === 'invented second' && doc.querySelector('#entry-account').value === 'sam'`))
  await evaluate('chrome.extension.getViews({type:\'popup\'})[0]?.close()')
  await send('browsingContext.close', { context })
  await evaluate('chrome.tabs.getCurrent().then(({ id }) => chrome.tabs.update(id, { active: true })).then(() => 1)')
  await click(browser, everywhere)
  await until(async () => !await runs())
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

async function check(number, host, ownServer, passkeySite) {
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
      await catchRequests(browser, passkeySite)
      await addMenuItem(browser)
      await saveLogin(browser, passkeySite)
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
  // Passkeys need a name, and `localhost` needs no certificate.
  const passkeys = createProxy(({ url }, answer) => {
    answer.setHeader('Content-Type', 'text/html')
    if (url === '/login')
      return answer.end('<form action="/in" method="post"><input autocomplete="username"><input type="password"><button>Sign in</button></form>')
    if (url === '/in')
      return answer.end('Welcome')
    answer.end(`<title>Passkeys</title><iframe></iframe><script>
      const isNative = () => navigator.credentials.get.toString().includes('get()')
      const bytes = length => new Uint8Array(length).fill(7)
      let last
      function ask(type, more) {
        last = undefined
        const user = { id: bytes(8), name: 'alex', displayName: 'Alex' }
        const publicKey = type === 'get'
          ? { challenge: bytes(32) }
          : { challenge: bytes(32), rp: { name: 'Shop' }, user, pubKeyCredParams: [{ type: 'public-key', alg: -7 }] }
        navigator.credentials[type]({ publicKey: { ...publicKey, ...more } }).then(
          it => last = { id: it.id, bytes: it.rawId.byteLength, isReal: it instanceof PublicKeyCredential },
          error => last = { error: error.name })
      }
    </script>`)
  })
  passkeys.listen(0, '127.0.0.1')
  await once(passkeys, 'listening')
  const passkeySite = `http://localhost:${passkeys.address().port}/`
  const server = await startServer()
  try {
    for (const result of await Promise.allSettled([
      check(153, host, server, passkeySite),
      check(162, host, server, passkeySite),
    ])) {
      if (result.status === 'rejected')
        throw result.reason
    }
  }
  finally {
    site.close()
    passkeys.close()
    await server.stop()
  }
}
