import type { ChildProcess } from 'node:child_process'
import type { IncomingMessage, ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import type { Readable, Writable } from 'node:stream'
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, readFileSync, rmSync, statfsSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { createServer as createSecureServer } from 'node:https'
import { tmpdir } from 'node:os'
import path from 'node:path'
import process from 'node:process'
import { setTimeout as sleep } from 'node:timers/promises'
import { chromium } from 'playwright'
import { chrome157 } from './chrome'

/**
 * Drives the built extension in headless Chrome, over a pipe. Playwright cannot do it: only over a pipe
 * does Chrome offer `Extensions.triggerAction`, a real click on the toolbar button, which opens the popup
 * and gives `activeTab`. And Playwright's keys have no native code: see `KEYS`.
 */

/** In milliseconds, for everything that is waited for here. */
const LIMIT = 15_000

/** What `launch` takes for `current`. In a run with `Y3P_CHROME=157`, all tests get that version. */
export const tested = process.env.Y3P_CHROME === '157'
  ? '157'
  : 'current'

const extensions = path.resolve(import.meta.dirname, '../../../apps/extension')
export const builds: Record<string, string> = {
  shipped: path.join(extensions, 'dist'),
  test: path.join(extensions, 'dist-test'),
}

/**
 * The code of each key on Windows, and the native one on Linux. Without the native one, Chrome drops a key
 * that the page did not take. Then Escape never closes the popup, and tests of it pass for nothing.
 */
const KEYS = {
  'Enter': [13, 36],
  'Escape': [27, 9],
  'Tab': [9, 23],
  ' ': [32, 65],
  'ArrowDown': [40, 116],
  'ArrowUp': [38, 111],
  'ArrowLeft': [37, 113],
  'ArrowRight': [39, 114],
  'Home': [36, 110],
  'End': [35, 115],
  'F8': [119, 74],
  'F': [70, 41],
} as const
export type Key = keyof typeof KEYS

export interface KeyOptions {
  shift?: boolean
  /** A shortcut of the extension also gives `activeTab`, as in a real browser. */
  alt?: boolean
  ctrl?: boolean
  /** How many more times the key comes before it is released, as when it is held down. */
  repeats?: number
}

export interface LaunchOptions {
  /** One of the two builds, or the folder of another extension. */
  extension: 'shipped' | 'test' | (string & {})
  /** `current` is the one of Playwright. See `tested`. */
  chrome: '157' | 'current'
  /** A folder that stays. Without it, the browser gets a new one that `close` and `kill` delete. */
  profile?: string
  args?: string[]
  /**
   * Hosts, like `http://127.0.0.1/*`, that the extension has from the start. In a headless browser nobody can answer
   * Chrome's question about them.
   */
  hosts?: string[]
  /** The same for permissions, like `identity`. */
  permissions?: string[]
  /**
   * In MiB: the profile is copied to a disk of this size, in memory, that only this browser sees. See
   * `fillDisk`. Only where `hasSmallDisks` is true.
   */
  disk?: number
  /** How many KiB are free on that disk when Chrome starts. Without it, all that the profile leaves. */
  free?: number
}

/** What a site answers: a page, a page with headers, or whatever the function does. */
export type Route
  = | string
    | { body: string, headers: Record<string, string> }
    | ((request: IncomingMessage, response: ServerResponse) => void)

export interface Site {
  /** Chrome finds every name that ends in `.localhost` on this computer. */
  url: (path: string, host?: string) => string
  /** The address of every request so far. */
  requests: string[]
}

interface Message {
  id?: number
  method?: string
  params?: any
  result?: any
  error?: { message: string }
  sessionId?: string
}

/** Waits until this gives something. `what` is for the error. */
export async function until<T>(find: () => T | Promise<T>, what: string): Promise<NonNullable<T>> {
  const end = Date.now() + LIMIT
  while (true) {
    const found = await find()
    if (found)
      return found
    if (Date.now() > end)
      throw new Error(`Waited ${LIMIT} ms for ${what}`)
    await sleep(20)
  }
}

/** The commands and events of Chrome's DevTools protocol. */
class Pipe {
  #lastId = 0
  #waiting = new Map<number, { resolve: (result: any) => void, reject: (error: Error) => void, sessionId?: string }>()
  #listeners = new Set<(message: Message) => void>()
  readonly #input: Writable

  constructor(chrome: ChildProcess) {
    this.#input = chrome.stdio[3] as Writable
    // Writing to a browser that is gone. The commands get their error below.
    this.#input.on('error', () => {})
    let text = ''
    ;(chrome.stdio[4] as Readable).setEncoding('utf8').on('data', (part: string) => {
      const messages = (text + part).split('\0')
      text = messages.pop()!
      messages.forEach(message => this.#receive(JSON.parse(message)))
    })
    chrome.on('exit', () => this.#rejectAll(() => true, 'The browser is gone'))
  }

  #receive(message: Message): void {
    if (message.id !== undefined) {
      const waiting = this.#waiting.get(message.id)
      if (message.error)
        waiting?.reject(new Error(message.error.message))
      else
        waiting?.resolve(message.result)
      return
    }
    if (message.method === 'Target.detachedFromTarget')
      this.#rejectAll(id => id === message.params.sessionId, 'The page is gone')
    this.#listeners.forEach(listener => listener(message))
  }

  #rejectAll(which: (sessionId?: string) => boolean, text: string): void {
    for (const { sessionId, reject } of [
      ...this.#waiting.values(),
    ]) {
      if (which(sessionId))
        reject(new Error(text))
    }
  }

  /** Gives what stops it. */
  listen(listener: (message: Message) => void): () => void {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  async send(method: string, params: object = {}, sessionId?: string): Promise<any> {
    const id = ++this.#lastId
    const { promise, resolve, reject } = Promise.withResolvers<any>()
    const timer = setTimeout(() => reject(new Error(`No answer in ${LIMIT} ms`)), LIMIT)
    this.#waiting.set(id, { resolve, reject, sessionId })
    this.#input.write(`${JSON.stringify({ id, method, params, sessionId })}\0`)
    try {
      return await promise
    }
    catch (error) {
      throw new Error(`${method}: ${(error as Error).message}`, { cause: error })
    }
    finally {
      clearTimeout(timer)
      this.#waiting.delete(id)
    }
  }
}

/** A page, a dedicated worker or the background worker. */
export class Context {
  /** @internal */
  constructor(protected readonly pipe: Pipe, protected readonly sessionId: string) {}

  send(method: string, params?: object): Promise<any> {
    return this.pipe.send(method, params, this.sessionId)
  }

  /** Runs a function there. What it gets and gives back is JSON. */
  async eval<T, A extends unknown[]>(run: (...args: A) => T, ...args: A): Promise<Awaited<T>> {
    const { result, exceptionDetails } = await this.send('Runtime.evaluate', {
      expression: `(${run})(...${JSON.stringify(args)})`,
      awaitPromise: true,
      returnByValue: true,
      // Otherwise `eval` works in what runs here, whatever the policy of the page says.
      allowUnsafeEvalBlockedByCSP: false,
    })
    if (exceptionDetails)
      throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    return result.value
  }
}

export class Page extends Context {
  #problems: string[] = []
  #isGone = false
  readonly #workers = new Map<string, { name: string, context: Context }>()

  /** @internal */
  constructor(pipe: Pipe, sessionId: string, readonly targetId: string) {
    super(pipe, sessionId)
    pipe.listen((message) => {
      if (message.sessionId === sessionId)
        this.#receive(message.method!, message.params)
      else if (message.method === 'Target.detachedFromTarget' && message.params.sessionId === sessionId)
        this.#isGone = true
    })
  }

  /** @internal */
  async start(): Promise<void> {
    // The first two also give what was there before, and what goes wrong in the workers of the page.
    await this.send('Runtime.enable')
    await this.send('Log.enable')
    await this.send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true })
  }

  #receive(method: string, params: any): void {
    if (method === 'Target.attachedToTarget' && params.targetInfo.type === 'worker') {
      const context = new Context(this.pipe, params.sessionId)
      this.#workers.set(params.sessionId, { name: params.targetInfo.title, context })
    }
    else if (method === 'Target.detachedFromTarget') {
      this.#workers.delete(params.sessionId)
    }
    else if (method === 'Runtime.exceptionThrown') {
      const { exception, text } = params.exceptionDetails
      this.#problems.push(exception?.description ?? text)
    }
    else if (method === 'Runtime.consoleAPICalled' && ['warning', 'error', 'assert'].includes(params.type)) {
      this.#problems.push(params.args.map((arg: any) => arg.value ?? arg.description).join(' '))
    }
    else if (method === 'Log.entryAdded' && ['warning', 'error'].includes(params.entry.level)) {
      const { text, url } = params.entry
      this.#problems.push(url
        ? `${text} (${url})`
        : text)
    }
  }

  /**
   * What went wrong in the page and its workers since the last call: violations of the page policy, errors
   * and warnings.
   */
  async violations(): Promise<string[]> {
    // Nobody would answer, and everything that it reported is here.
    if (this.#isGone)
      return this.#problems.splice(0)
    // What was reported before this is here when it has an answer. A frozen page has none.
    const answered = this.eval(() => new Promise<void>(resolve => setTimeout(resolve))).catch(() => {})
    await Promise.race([
      answered,
      sleep(1000),
    ])
    return this.#problems.splice(0)
  }

  /** Waits for a violation that the test caused, and takes it. */
  async violation(): Promise<string> {
    return await until(() => this.#problems.shift(), 'a violation')
  }

  /** The dedicated workers of this page that have this name and still run. */
  workers(name: string): Context[] {
    return [
      ...this.#workers.values(),
    ].filter(worker => worker.name === name).map(({ context }) => context)
  }

  /** The last one of them, as soon as there is one. */
  async worker(name: string): Promise<Context> {
    return await until(() => this.workers(name).at(-1), `worker ${name}`)
  }

  async isOpen(): Promise<boolean> {
    const { targetInfos } = await this.pipe.send('Target.getTargets')
    return targetInfos.some((target: any) => target.targetId === this.targetId)
  }

  /** Waits until it is gone. */
  async closed(): Promise<void> {
    await until(async () => !await this.isOpen(), 'the page to close')
  }

  async close(): Promise<void> {
    await this.pipe.send('Target.closeTarget', { targetId: this.targetId })
    await this.closed()
  }

  /** Moves the mouse to the middle of an element. */
  async hover(selector: string): Promise<{ x: number, y: number }> {
    const point = await until(() => this.eval((selector) => {
      const element = document.querySelector(selector)
      element?.scrollIntoView({ block: 'nearest' })
      const box = element?.getBoundingClientRect()
      return box?.width
        ? { x: box.x + box.width / 2, y: box.y + box.height / 2 }
        : null
    }, selector), `element ${selector}`)
    await this.#input('Input.dispatchMouseEvent', { type: 'mouseMoved', ...point })
    return point
  }

  /** Clicks with the mouse on the middle of an element. `count`: 2 for the second click of a double click. */
  async click(selector: string, { ctrl = false, count = 1 } = {}): Promise<void> {
    const point = await this.hover(selector)
    const modifiers = 2 * Number(ctrl)
    await this.#input('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      ...point,
      button: 'left',
      buttons: 1,
      clickCount: count,
      modifiers,
    })
    await this.#input('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      ...point,
      button: 'left',
      clickCount: count,
      modifiers,
    })
  }

  /** Types into the element that has the focus. */
  async type(text: string): Promise<void> {
    await this.send('Input.insertText', { text })
  }

  /** Presses and releases a key. */
  async key(key: Key, { shift = false, alt = false, ctrl = false, repeats = 0 }: KeyOptions = {}): Promise<void> {
    const [windowsVirtualKeyCode, nativeVirtualKeyCode] = KEYS[key]
    const params = {
      key,
      code: { ' ': 'Space', 'F': 'KeyF' }[key as string] ?? key,
      windowsVirtualKeyCode,
      nativeVirtualKeyCode,
      modifiers: Number(alt) + 2 * Number(ctrl) + 8 * Number(shift),
    }
    const text = { 'Enter': '\r', ' ': ' ' }[key as string]
    for (let i = 0; i <= repeats; i++) {
      await this.#input('Input.dispatchKeyEvent', {
        type: text ? 'keyDown' : 'rawKeyDown',
        text,
        autoRepeat: i > 0,
        ...params,
      })
    }
    await this.#input('Input.dispatchKeyEvent', { type: 'keyUp', ...params })
  }

  /** A click or a key can close the page, and then nobody answers. */
  async #input(method: string, params: object): Promise<void> {
    try {
      await this.send(method, params)
    }
    catch (error) {
      if (await this.isOpen())
        throw error
    }
  }
}

/** All browsers whose violations nobody has asked for yet. */
const browsers = new Set<Browser>()

/** Takes the violations of all pages of the extension, in all browsers. `check.ts` calls it after each test. */
export async function takeViolations(): Promise<string[]> {
  const all = await Promise.all([...browsers].map(browser => browser.violations()))
  return all.flat()
}

export class Browser {
  readonly #chrome: ChildProcess
  readonly #pipe: Pipe
  readonly #profile: string
  readonly #disk: number
  /** Deletes the profile, if it is not one that stays. */
  readonly #clean: () => void
  /** The pages of the extension, also those that are closed. */
  readonly #pages = new Set<Page>()
  /** The tab of each page that `page` opened. */
  readonly #tabs = new Map<Page, string>()
  readonly #stopSites: (() => void)[] = []
  /** The id of the extension. */
  id = ''

  /** @internal */
  constructor(chrome: ChildProcess, profile: string, disk: number, clean: () => void) {
    this.#chrome = chrome
    this.#pipe = new Pipe(chrome)
    this.#profile = profile
    this.#disk = disk
    this.#clean = clean
    browsers.add(this)
  }

  /** @internal */
  async load(folder: string): Promise<void> {
    const { id } = await this.send('Extensions.loadUnpacked', { path: folder })
    this.id = id
  }

  send(method: string, params?: object): Promise<any> {
    return this.#pipe.send(method, params)
  }

  /** The address of a file of the extension. */
  url(file: string): string {
    return `chrome-extension://${this.id}/${file}`
  }

  /** Opens a page of the extension, or another address, in a new tab in front. */
  async page(address: string): Promise<Page> {
    const url = address.includes(':')
      ? address
      : this.url(address)
    const { targetId: tab } = await this.send('Target.createTarget', { url, forTab: true })
    const page = await this.#attach(await this.#pageIn(tab), url)
    this.#tabs.set(page, tab)
    return page
  }

  /** The id of the page in a tab. Chrome has two targets for them, and `click` needs the tab. */
  async #pageIn(tab: string): Promise<string> {
    const { sessionId } = await this.send('Target.attachToTarget', { targetId: tab, flatten: true })
    let found: string | undefined
    const stop = this.#pipe.listen(({ method, params, sessionId: from }) => {
      if (method === 'Target.attachedToTarget' && from === sessionId)
        found = params.targetInfo.targetId
    })
    await this.#pipe.send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }, sessionId)
    const page = await until(() => found, 'the page in the new tab')
    stop()
    await this.send('Target.detachFromTarget', { sessionId })
    return page
  }

  /**
   * Clicks on the button of the extension in the toolbar while this page is in front. That gives `activeTab`
   * for it.
   */
  async click(page: Page): Promise<void> {
    await this.send('Extensions.triggerAction', {
      id: this.id,
      targetId: this.#tabs.get(page),
    })
  }

  /** The popup, as soon as it is open. It is another file if a test chose one with `chrome.action.setPopup`. */
  popup(file = 'popup.html'): Promise<Page> {
    return this.opened(file)
  }

  /** The page with this file that the extension opened itself, as soon as it is there. */
  async opened(file: string): Promise<Page> {
    const url = this.url(file)
    const inTabs = new Set([
      ...this.#tabs.keys(),
    ].map(({ targetId }) => targetId))
    const found = await until(async () => {
      const { targetInfos } = await this.send('Target.getTargets')
      return targetInfos.find((target: any) =>
        target.type === 'page' && target.url.split(/[?#]/)[0] === url && !inTabs.has(target.targetId))
    }, file)
    return this.#attach(found.targetId, url)
  }

  async #attach(targetId: string, url: string): Promise<Page> {
    // `violations` may have it already. Attached twice, it would give everything twice.
    const page = [...this.#pages].find(page => page.targetId === targetId) ?? await this.#start(targetId, url)
    // Asking fails while the tab goes from its first, empty page to this one.
    await until(() => page.eval(url =>
      document.readyState === 'complete' && (location.href !== 'about:blank' || url === 'about:blank'), url).catch(() => false), `${url} to load`)
    return page
  }

  /** Chrome also gives what the page reported before this. */
  async #start(targetId: string, url: string): Promise<Page> {
    const { sessionId } = await this.send('Target.attachToTarget', { targetId, flatten: true })
    const page = new Page(this.#pipe, sessionId, targetId)
    if (url.startsWith(this.url('')))
      this.#pages.add(page)
    await page.start()
    return page
  }

  /**
   * The background worker, when it runs. Chrome does not stop it any more while the test has it. So nobody asks
   * for its violations but a test that wants them.
   */
  async background(): Promise<Page> {
    const worker = await until(async () => {
      const { targetInfos } = await this.send('Target.getTargets')
      return targetInfos.find((target: any) =>
        target.type === 'service_worker' && target.url.startsWith(this.url('')))
    }, 'the background worker')
    const { sessionId } = await this.send('Target.attachToTarget', { targetId: worker.targetId, flatten: true })
    const background = new Page(this.#pipe, sessionId, worker.targetId)
    await background.start()
    // Before, its script may not have run yet.
    await until(() => background.eval(() => (globalThis as any).serviceWorker.state === 'activated'), 'the background worker to start')
    return background
  }

  /** The profile as this browser sees it, also on a small disk. Only while it runs. */
  get profile(): string {
    return `/proc/${this.#chrome.pid}/root${this.#profile}`
  }

  /** Leaves this many KiB free on the small disk of `launch`. */
  fillDisk(free: number): void {
    const folder = this.profile
    const filling = path.join(folder, 'filling')
    rmSync(filling, { force: true })
    const { bavail, blocks, bsize } = statfsSync(folder)
    if (blocks * bsize !== this.#disk * 1024 ** 2)
      throw new Error('Not the small disk of this browser')
    try {
      writeFileSync(filling, new Uint8Array(Math.max(0, bavail * bsize - free * 1024)))
    }
    catch (error) {
      // The browser took some of the space at this moment. Then the disk is full.
      if ((error as NodeJS.ErrnoException).code !== 'ENOSPC')
        throw error
    }
  }

  /** Stops a page as Chrome does to save energy: its workers and timers stand still. */
  async freeze(page: Page): Promise<void> {
    await page.send('Page.enable')
    await page.send('Page.setWebLifecycleState', { state: 'frozen' })
  }

  /**
   * A web site on this computer, until the browser is closed. A path without a route is not found. Chrome
   * opens a secure one, under any name, only if it was started with `ANY_SITE`.
   */
  async site(routes: Record<string, Route>, { secure = false } = {}): Promise<Site> {
    const scheme = secure
      ? 'https'
      : 'http'
    const requests: string[] = []
    const answer = (request: IncomingMessage, response: ServerResponse) => {
      const { pathname, href } = new URL(request.url!, `${scheme}://${request.headers.host}`)
      requests.push(href)
      const route = routes[pathname]
      if (typeof route === 'function')
        return route(request, response)
      const { body, headers } = typeof route === 'string'
        ? { body: route, headers: {} }
        : route ?? {}
      response.writeHead(route ? 200 : 404, { 'content-type': 'text/html; charset=utf-8', ...headers }).end(body)
    }
    const server = secure
      ? createSecureServer(certificate(), answer)
      : createServer(answer)
    await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
    this.#stopSites.push(() => {
      server.closeAllConnections()
      server.close()
    })
    const { port } = server.address() as AddressInfo
    return {
      url: (path, host = '127.0.0.1') => `${scheme}://${host}:${port}${path}`,
      requests,
    }
  }

  /**
   * What `Page.violations` gives, of all pages of the extension. Also of those that the test did not ask
   * for, if they are still open.
   */
  async violations(): Promise<string[]> {
    if (this.#isRunning())
      await this.#startOthers()
    const all = await Promise.all([...this.#pages].map(page => page.violations()))
    if (!this.#isRunning())
      browsers.delete(this)
    return all.flat()
  }

  #isRunning(): boolean {
    return this.#chrome.exitCode === null && this.#chrome.signalCode === null
  }

  /** Attaches to the pages that the extension opened itself, and to a popup that nobody asked for. */
  async #startOthers(): Promise<void> {
    const known = new Set([...this.#pages].map(page => page.targetId))
    const { targetInfos } = await this.send('Target.getTargets')
    const others = targetInfos.filter((target: any) =>
      target.type === 'page' && target.url.startsWith(this.url('')) && !known.has(target.targetId))
    await Promise.all(others.map(async ({ targetId, url }: any) => {
      try {
        await this.#start(targetId, url)
      }
      catch (error) {
        // It may close at this moment.
        const { targetInfos } = await this.send('Target.getTargets')
        if (targetInfos.some((target: any) => target.targetId === targetId))
          throw error
      }
    }))
  }

  /** Closes it as a user does. */
  async close(): Promise<void> {
    if (this.#isRunning())
      await this.send('Browser.close').catch(() => {})
    await this.#end(5000)
  }

  /** Ends all its processes at once, like a crash. */
  async kill(): Promise<void> {
    await this.#end(0)
  }

  async #end(wait: number): Promise<void> {
    const { pid } = this.#chrome
    if (this.#isRunning()) {
      const exit = once(this.#chrome, 'exit')
      await Promise.race([
        exit,
        sleep(wait),
      ])
      try {
        // The group: the main process and those that it started.
        process.kill(-pid!, 'SIGKILL')
      }
      catch {
        // All of them are gone already.
      }
      await exit
    }
    this.#stopSites.forEach(stop => stop())
    this.#clean()
  }
}

/**
 * Starts a program that alone sees a disk in memory in this folder, with a copy of what the folder has. It is
 * gone when the program ends.
 */
function onSmallDisk(folder: string, size: number, program: string, free?: number): string[] {
  // After `mount`, `.` is still the folder below. Writing without end leaves nothing, and `room` what is asked.
  const mount = `
    cd "$2" && mount -t tmpfs -o size="$1"m tmpfs "$2" && cp -a . "$2" && cd "$2" || exit
    if [ "$3" ]; then
      head -c "$3"K /dev/zero > room && ! cat /dev/zero > filling 2> /dev/null && rm room || exit
    fi
    shift 3 && exec "$@"`
  return [
    ...'unshare --user --map-current-user --keep-caps --mount sh -c'.split(' '),
    mount,
    'sh',
    String(size),
    folder,
    String(free ?? ''),
    program,
  ]
}

/** Whether this computer lets a user make the disk of `disk`. */
export function hasSmallDisks(): boolean {
  const folder = mkdtempSync(path.join(tmpdir(), 'y3p-disk-'))
  const [program, ...args] = onSmallDisk(folder, 1, 'true')
  const { status } = spawnSync(program!, args)
  rmSync(folder, { recursive: true })
  return status === 0
}

/** For `launch`: every name is this computer, and the certificate of its secure sites is good enough. */
export const ANY_SITE = [
  '--host-resolver-rules=MAP * 127.0.0.1',
  '--ignore-certificate-errors',
]

/** A new key and a certificate for it, for one site. Needs `openssl`. */
export function certificate(): { key: string, cert: string } {
  const pem = execFileSync('openssl', [
    'req',
    '-x509',
    ...[
      '-newkey',
      'ec',
      '-pkeyopt',
      'ec_paramgen_curve:prime256v1',
      '-nodes',
    ],
    ...['-subj', '/CN=localhost', '-days', '2'],
    ...['-keyout', '-', '-out', '-'],
  ], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  })
  return { key: pem, cert: pem }
}

/** An older version of the extension that had the hosts from the start: Chrome remembers that the user agreed. */
async function allow(browser: Browser, build: string, hosts: string[], permissions: string[]): Promise<void> {
  const { name, key } = JSON.parse(readFileSync(path.join(build, 'manifest.json'), 'utf8'))
  const folder = mkdtempSync(path.join(tmpdir(), 'y3p-hosts-'))
  try {
    writeFileSync(path.join(folder, 'manifest.json'), JSON.stringify({
      manifest_version: 3,
      name,
      key,
      version: '0.0.0',
      host_permissions: hosts,
      permissions,
    }))
    await browser.load(folder)
  }
  finally {
    rmSync(folder, { recursive: true, force: true })
  }
}

/** Starts headless Chrome with the extension. The test closes it. */
export async function launch({ extension, chrome, profile, disk = 0, free, args = [], hosts = [], permissions = [] }: LaunchOptions): Promise<Browser> {
  const program = chrome === '157' || tested === '157'
    ? await chrome157()
    : chromium.executablePath()
  const folder = profile ?? mkdtempSync(path.join(tmpdir(), 'y3p-chrome-'))
  const [command, ...before] = disk
    ? onSmallDisk(folder, disk, program, free)
    : [program]
  const child = spawn(command!, [
    ...before,
    '--headless=new',
    '--remote-debugging-pipe',
    '--enable-unsafe-extension-debugging',
    `--user-data-dir=${folder}`,
    // Larger than the popup: headless Chrome cuts it to its screen.
    '--window-size=1200,900',
    '--screen-info={1200x900}',
    '--no-first-run',
    '--disable-background-networking',
    '--disable-component-update',
    '--disable-sync',
    // The computers of GitHub do not let Chrome make its sandbox.
    ...(process.env.CI
      ? ['--no-sandbox']
      : []),
    ...args,
    'about:blank',
  ], {
    // A group of its own: see `kill`.
    detached: true,
    stdio: [
      'ignore',
      'ignore',
      'ignore',
      'pipe',
      'pipe',
    ],
  })
  const browser = new Browser(child, folder, disk, () => {
    if (!profile)
      rmSync(folder, { recursive: true, force: true, maxRetries: 5 })
  })
  try {
    const build = builds[extension] ?? path.resolve(extension)
    if (hosts.length || permissions.length)
      await allow(browser, build, hosts, permissions)
    await browser.load(build)
  }
  catch (error) {
    await browser.kill()
    throw error
  }
  return browser
}
