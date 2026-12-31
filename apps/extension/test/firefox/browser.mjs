import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import process from 'node:process'
import { createInterface } from 'node:readline'
import { setTimeout as delay } from 'node:timers/promises'

// SHA256SUMS of the corresponding Mozilla releases.
const releases = {
  153: ['153.9.0esr', '59d3245692ab4522bac50a8fe06d55e5783f95fe0bae9416bc93b113d3d8bc99'],
  162: ['162.0.2', '3d49013a713e8b3d17782bfc691fc1990f8a29b95c6548b6916b9c7a15106a31'],
}
async function program(number) {
  if (process.platform !== 'linux' || process.arch !== 'x64')
    throw new Error('The pinned Firefox builds need Linux x64')
  const folder = path.join(os.homedir(), '.cache/y3p/firefox', String(number))
  const binary = path.join(folder, 'firefox')
  if (!fs.existsSync(binary)) {
    const [version, hash] = releases[number]
    const url = `https://archive.mozilla.org/pub/firefox/releases/${version}/linux-x86_64/en-US/firefox-${version}.tar.xz`
    const response = await fetch(url)
    if (!response.ok)
      throw new Error(response.statusText)
    const bytes = new Uint8Array(await response.arrayBuffer())
    if (createHash('sha256').update(bytes).digest('hex') !== hash)
      throw new Error(url)
    fs.mkdirSync(path.dirname(folder), { recursive: true })
    const temp = fs.mkdtempSync(`${folder}-`)
    try {
      execFileSync('tar', ['-xJ', '-C', temp], { input: bytes })
      fs.renameSync(path.join(temp, 'firefox'), folder)
    }
    finally {
      fs.rmSync(temp, { recursive: true })
    }
  }
  return binary
}

export async function until(read) {
  for (let i = 0; i < 150; i++) {
    const result = await read()
    if (result)
      return result
    await delay(100)
  }
  throw new Error(String(read))
}

function checkWorker() {
  const globals = 'fetch XMLHttpRequest WebSocket EventSource WebTransport Worker SharedWorker importScripts indexedDB caches BroadcastChannel FontFace fonts Notification chrome browser'
  for (const [target, names] of [
    [globalThis, globals],
    [navigator, 'storage locks serial serviceWorker sendBeacon permissions'],
  ]) {
    for (const name of names.split(' ')) {
      for (let owner = target; owner; owner = Object.getPrototypeOf(owner)) {
        const property = Object.getOwnPropertyDescriptor(owner, name)
        if (property && (property.configurable || property.writable || property.get || property.value !== undefined))
          globalThis.close()
      }
    }
  }
}

export async function firefox(number, folder, test) {
  const profile = fs.mkdtempSync(path.join(folder, 'profile-'))
  const extension = path.join(profile, 'extension')
  fs.cpSync(path.resolve(import.meta.dirname, '../../dist-firefox'), extension, { recursive: true })
  // A temporary copy opens its own tab and already has permission for the local test servers.
  fs.writeFileSync(path.join(extension, 'watch.html'), '<!doctype html><title>Alarm test</title>')
  const manifest = path.join(extension, 'manifest.json')
  const settings = JSON.parse(fs.readFileSync(manifest, 'utf8'))
  settings.host_permissions = ['http://127.0.0.1/*', 'https://127.0.0.1/*', 'http://localhost/*']
  fs.writeFileSync(manifest, JSON.stringify(settings))
  // In place of the window for passkeys.
  if (!fs.existsSync(path.join(extension, 'passkey.html')))
    fs.writeFileSync(path.join(extension, 'passkey.html'), '<!doctype html><title>Passkey test</title>')
  // Nobody can press the shortcut here. This hears of the same listener.
  const background = path.join(extension, 'background.js')
  fs.writeFileSync(background, `{
  const { onCommand } = chrome.commands
  const add = onCommand.addListener.bind(onCommand)
  onCommand.addListener = (listener) => {
    add(listener)
    chrome.runtime.onMessage.addListener(({ press }) => {
      if (press)
        chrome.tabs.get(press).then(tab => listener('fill', tab))
    })
  }
}
${fs.readFileSync(background, 'utf8')}`)
  // Run after the worker has installed its listener. A failed check stops it before it can read the QR code.
  fs.appendFileSync(path.join(extension, 'assets/import-worker.js'), `
(${checkWorker})()`)
  fs.appendFileSync(path.join(extension, 'background.js'), '\nchrome.runtime.onInstalled.addListener(()=>chrome.tabs.create({url:"vault.html"}))')
  const prefs = {
    'browser.download.folderList': 2,
    'browser.download.dir': folder,
    'browser.download.useDownloadDir': true,
    'browser.shell.checkDefaultBrowser': false,
    'browser.download.alwaysOpenPanel': false,
    'extensions.background.idle.timeout': 2000,
    // Says yes to what an extension asks for: nobody can press the button of Firefox here.
    'extensions.webextOptionalPermissionPrompts': false,
    // Only a pretended reader, for the passkeys of Firefox itself
    'security.webauth.webauthn_enable_softtoken': true,
    'security.webauth.webauthn_enable_usbtoken': false,
  }
  fs.writeFileSync(path.join(profile, 'user.js'), Object.entries(prefs).map(([key, value]) => `user_pref("${key}", ${JSON.stringify(value)});`).join('\n'))
  const child = spawn(await program(number), [
    '-headless',
    '-no-remote',
    '-profile',
    profile,
    '--remote-debugging-port',
    '0',
  ], {
    env: { ...process.env, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: '1' },
  })
  const exited = once(child, 'exit')
  try {
    let address
    createInterface({ input: child.stderr }).on('line', (line) => {
      address ??= /WebDriver BiDi listening on (ws:\/\/\S+)/.exec(line)?.[1]
    })
    const socket = new WebSocket(`${await until(() => address)}/session`)
    await once(socket, 'open')
    let id = 0
    const waiting = new Map()
    socket.onclose = () => {
      for (const pending of waiting.values())
        pending.reject(new Error('Firefox disconnected'))
    }
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(data)
      if (message.type === 'event')
        return
      const reply = waiting.get(message.id)
      waiting.delete(message.id)
      if (message.error)
        reply.reject(new Error(message.message))
      else reply.resolve(message.result)
    }
    function send(method, params = {}) {
      const reply = Promise.withResolvers()
      waiting.set(++id, reply)
      socket.send(JSON.stringify({ id, method, params }))
      return reply.promise
    }
    await send('session.new', {
      capabilities: {
        alwaysMatch: { acceptInsecureCerts: true },
      },
    })
    await send('webExtension.install', {
      extensionData: { type: 'path', path: extension },
    })
    const { context } = await until(async () => (await send('browsingContext.getTree')).contexts.find(c => c.url.endsWith('/vault.html')))
    async function evaluate(expression, target = context) {
      const result = await send('script.evaluate', {
        target: { context: target },
        expression,
        awaitPromise: true,
      })
      if (result.exceptionDetails)
        throw new Error(result.exceptionDetails.text)
      return result.result.value
    }
    try {
      await test({ evaluate, send, context })
    }
    catch (error) {
      console.error(`Firefox ${number}\n${await evaluate('document.body.innerText').catch(() => '')}`)
      throw error
    }
    socket.close()
  }
  finally {
    child.kill()
    await exited
  }
}
