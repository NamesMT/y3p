import type { Codes, PictureJob, Read } from '@local/app/import/reader'
import type { PictureState } from '@local/app/useImport'
import type { Browser, Page } from '@local/browser-tests'
import type { Found } from '@y3p/import'
import type { Look } from './codes'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { launch } from '@local/browser-tests'
import { loadImport } from '@y3p/import'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { COUNTER_LINK, darkIn, EXPORT, gifOf, KIT, LINK, OTHER_LINK, png, pngOf, sideOf, svg, WEBSITE } from './codes'
import { create, ready } from './vault-help'

// Real clicks on the toolbar button and the real popup and full page. These have no screens yet, so the tests
// load the modules into them, from the script of the page for tests.

declare const states: PictureState[]
declare const stop: AbortController
declare const held: () => void
declare const after3Minutes: () => void
declare const after10Seconds: () => void
declare const taken: Uint8Array
declare const refused: Uint8Array

const ALEX = 'Northwind, alex@mail.example'
const MINH = 'Shop, minh'

/** What a page shows, in the middle of a few words. */
const body = (...codes: string[]) => `<title>A page</title><h1>Set up your phone</h1><p>Scan this:</p>${codes.join(' ')}`

let browser: Browser
/** Where the page for tests has its modules. */
let modulesUrl: string
const opened: Page[] = []

async function start(density = 1): Promise<void> {
  browser = await launch({
    extension: 'test',
    chrome: 'current',
    args: [`--screen-info={${1200 * density}x${900 * density} devicePixelRatio=${density}}`],
  })
  const page = await browser.page('test.html')
  modulesUrl = await page.eval(() => document.querySelector('script')!.src)
  await page.close()
}

async function open(address: string): Promise<Page> {
  const page = await browser.page(address)
  opened.push(page)
  return page
}

async function site(content: string): Promise<Page> {
  const { url } = await browser.site({ '/': content })
  return await open(url('/'))
}

async function withModules(page: Page): Promise<Page> {
  // As text: Vitest changes `import` in functions.
  await page.send('Runtime.evaluate', { expression: `import(${JSON.stringify(modulesUrl)})` })
  await vi.waitFor(async () => expect(await page.eval(() => 'modules' in globalThis)).toBe(true), { timeout: 5000 })
  return page
}

async function popupOn(page: Page): Promise<Page> {
  await browser.click(page)
  const popup = await withModules(await browser.popup())
  // The app in the full page would take the picture itself, so a new one is the page for tests.
  await popup.eval(() => {
    const { create } = chrome.tabs
    chrome.tabs.create = (({ url, ...tab }: chrome.tabs.CreateProperties) =>
      create({
        ...tab,
        url: url!.replace('vault.html', 'test.html'),
      })) as typeof create
  })
  return popup
}

/** Closes what the test left open. A page that is gone is no fault. */
async function closeAll(): Promise<void> {
  for (const page of opened.splice(0)) {
    if (await page.isOpen())
      await page.close()
  }
}

/** Keeps hold of the picture that `capture` takes in this popup. */
async function watchPicture(popup: Page): Promise<void> {
  await popup.eval(() => {
    const real = Uint8Array.fromBase64
    Uint8Array.fromBase64 = (text) => {
      const taken = real.call(Uint8Array, text)
      Object.assign(globalThis, { taken })
      return taken
    }
  })
}

const isTakenWiped = (popup: Page) => popup.eval(() => taken.length > 1000 && taken.every(byte => byte === 0))

interface Seen {
  state: 'read'
  entries: string[]
  refused: string[]
  problems: string[]
}

let lastCapture = 0
/** Chrome allows two captures in a second. No user is faster than that, but these tests are. */
async function mayCapture(): Promise<void> {
  await sleep(Math.max(1, lastCapture + 800 - Date.now()))
  lastCapture = Date.now()
}

/** Captures the page in front from its popup, and gives what the user would see. */
async function scan(page: Page): Promise<Seen | { state: string }> {
  await mayCapture()
  const popup = await popupOn(page)
  const seen = await popup.eval(async () => {
    const captured = await modules.capture()
    if (captured.state !== 'read')
      return { state: captured.state }
    const text = (bytes: Uint8Array | null) => new TextDecoder().decode(bytes ?? new Uint8Array())
    const found = captured.codes.flatMap(code => 'found' in code
      ? code.found
      : [])
    return {
      state: captured.state,
      entries: found.flatMap(({ entries }) => entries).map(({ name, account }) => `${text(name)}, ${text(account)}`),
      refused: found.flatMap(({ refused }) => refused).map(({ name, reason }) => `${text(name)}, ${reason}`),
      problems: captured.codes.flatMap(code => 'problem' in code
        ? code.problem
        : []).toSorted(),
    }
  })
  await popup.close()
  return seen
}

function read(seen: Partial<Seen>): Seen {
  return {
    state: 'read',
    entries: [],
    refused: [],
    problems: [],
    ...seen,
  }
}

afterEach(closeAll)

describe.each([1, 2])('scans a page at density %d', (density) => {
  beforeAll(() => start(density))
  afterAll(() => browser?.close())

  it.each([
    0.5,
    0.75,
    1,
    1.5,
    2,
  ])('and zoom %d', async (zoom) => {
    const pages: [string, string[]][] = [
      [
        body(svg(LINK)),
        [ALEX],
      ],
      [
        body(svg(LINK, { scale: 3 }), svg(OTHER_LINK)),
        [ALEX, MINH],
      ],
      [
        body(),
        [],
      ],
    ]
    for (const [content, entries] of pages) {
      const page = await site(content)
      const popup = await popupOn(page)
      await popup.eval(async (zoom) => {
        const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
        await chrome.tabs.setZoom(tab!.id!, zoom)
      }, zoom)
      await popup.close()
      await expect.poll(() => page.eval(() => new Promise(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve(devicePixelRatio)))))).toBe(zoom * density)

      const seen = await scan(page) as Seen
      expect({
        ...seen,
        entries: seen.entries.toSorted(),
      }).toEqual(read({ entries }))
      await closeAll()
    }
  })
})

describe('at the usual density', () => {
  beforeAll(() => start())
  afterAll(() => browser?.close())

  describe('scans', () => {
    it.each<[string, string, Look]>([
      ['a white card on a dark page', '#0d1117', {}],
      [
        'a light code on a dark page',
        '#0d1117',
        { dark: '#e6edf3', light: 'none', margin: 0 },
      ],
      [
        'white on black',
        '#000',
        { dark: '#fff', light: '#000' },
      ],
      [
        'blue',
        '#fff',
        { dark: '#1d4ed8' },
      ],
      [
        'orange',
        '#fff',
        { dark: '#f97316' },
      ],
      [
        'green on cream',
        '#fef9e7',
        { dark: '#166534', light: '#fef9e7' },
      ],
      [
        'pale grey',
        '#fff',
        { dark: '#a3a3a3' },
      ],
      [
        'grey on slate',
        '#1e293b',
        { dark: '#94a3b8', light: '#1e293b' },
      ],
    ])('%s', async (_what, background, look) => {
      const page = await site(`<body style="background: ${background}">${body(svg(LINK, look))}`)
      expect(await scan(page)).toEqual(read({
        entries: [ALEX],
      }))
    })

    it('what is no login too, and says so', async () => {
      const small = { scale: 3 }
      const page = await site(body(svg(COUNTER_LINK, small), svg(KIT, small), svg(WEBSITE, small)))
      expect(await scan(page)).toEqual(read({
        refused: ['Bank, counter'],
        problems: ['NotRecognised', 'RecoveryKit'],
      }))
    })

    it('nothing more if it is told to stop', async () => {
      await mayCapture()
      const popup = await popupOn(await site(body(svg(LINK))))
      await watchPicture(popup)
      expect(await popup.eval(() => {
        const stop = new AbortController()
        const captured = modules.capture(stop.signal)
        stop.abort('locked')
        return captured.catch(reason => reason)
      })).toBe('locked')
      expect(await isTakenWiped(popup)).toBe(true)
      await popup.close()
    })

    it('no longer than the limit, and keeps the picture for a box', async () => {
      await mayCapture()
      const popup = await popupOn(await site(body(svg(LINK))))
      expect(await popup.eval(async () => {
        const real = setTimeout
        globalThis.setTimeout = ((run: () => void, ms: number, ...rest: []) =>
          real(run, ms === modules.PICTURE_LIMIT
            ? 0
            : ms, ...rest)) as typeof setTimeout
        const captured = await modules.capture()
        return captured.state === 'failed' && [captured.problem, captured.picture.length > 1000]
      })).toEqual(['TimeOver', true])
      await popup.close()
    })

    it('no page without a click on the button', async () => {
      const app = await withModules(await open('test.html'))
      await site(body(svg(LINK)))
      expect(await app.eval(() => modules.capture())).toEqual({ state: 'notAllowed' })
    })
  })

  describe('reads in a worker of its own', () => {
    let page: Page
    beforeEach(async () => {
      page = await withModules(await open('test.html'))
      // What takes bytes and gives them back does it in base64, because `eval` sends JSON.
      await page.eval(() => {
        Object.assign(globalThis, {
          stop: new AbortController(),
        })
      })
    })

    /** Reads a picture from here with the usual limit. */
    async function readPicture(picture: Uint8Array, options: Partial<PictureJob> = {}): Promise<string[] | Codes> {
      return await page.eval(async (picture, options) => {
        const answer = await modules.readOnce({
          type: 'picture',
          want: 'login',
          from: 'page',
          picture: Uint8Array.fromBase64(picture),
          ...options,
        }, modules.PICTURE_LIMIT)
        return 'codes' in answer
          ? answer.codes.map(code => 'found' in code
              ? new TextDecoder().decode(code.found.entries[0]!.name)
              : code.problem)
          : answer
      }, picture.toBase64(), options)
    }

    it.each(['image/png', 'image/jpeg', 'image/webp'])('%s', async (type) => {
      const picture = Uint8Array.fromBase64(await page.eval(async (png, type) => {
        const bitmap = await createImageBitmap(new Blob([
          Uint8Array.fromBase64(png),
        ]))
        const canvas = new OffscreenCanvas(bitmap.width, bitmap.height)
        canvas.getContext('2d')!.drawImage(bitmap, 0, 0)
        const file = await canvas.convertToBlob({ type })
        return new Uint8Array(await file.arrayBuffer()).toBase64()
      }, pngOf(LINK).toBase64(), type))
      expect(await readPicture(picture)).toEqual(['Northwind'])
      expect(await readPicture(picture, { from: 'file' })).toEqual(['Northwind'])
    })

    it('image/gif', async () => {
      expect(await readPicture(gifOf(LINK))).toEqual(['Northwind'])
    })

    it('a photo, with what a page does not need', async () => {
      // The dark lines between the pixels of a screen
      const isDark = darkIn(LINK)
      const photo = png(sideOf(LINK), sideOf(LINK), (x, y) => x % 2 === 1 || isDark(x, y))
      expect(await readPicture(photo, { from: 'file' })).toEqual(['Northwind'])
      expect(await readPicture(photo)).toEqual([])
    })

    it('a small code in a box', async () => {
      const web = await site(body(svg(OTHER_LINK), svg(LINK, { scale: 1.5 }), svg(WEBSITE)))
      const box = await web.eval(() => {
        const { x, y, width, height } = document.querySelectorAll('svg')[1]!.getBoundingClientRect()
        return { x, y, width, height }
      })
      await mayCapture()
      const popup = await popupOn(web)
      const names = await popup.eval(async ({ x, y, width, height }) => {
        const captured = await modules.capture()
        if (captured.state !== 'read')
          return captured.state
        // Around the code with its space, wide, and tight.
        return await Promise.all([0, 20, -6].map(async (more) => {
          const answer = await modules.readOnce({
            type: 'picture',
            want: 'login',
            from: 'page',
            picture: captured.picture,
            box: {
              x: x - more,
              y: y - more,
              width: width + 2 * more,
              height: height + 2 * more,
            },
          }, modules.PICTURE_LIMIT)
          return 'codes' in answer && answer.codes.map(code =>
            'found' in code && new TextDecoder().decode(code.found.entries[0]!.name))
        }))
      }, box)
      expect(names).toEqual([
        ['Northwind'],
        ['Northwind'],
        ['Northwind'],
      ])
      await popup.close()
    })

    it('nothing in a box beside the picture', async () => {
      const picture = pngOf(LINK)
      for (const at of [-1000, 1000]) {
        expect(await readPicture(picture, {
          box: {
            x: at,
            y: at,
            width: 100,
            height: 100,
          },
        })).toEqual([])
      }
    })

    it('no longer than the limit, and then the next picture', async () => {
      const [answer, ms] = await page.eval(async () => {
        // A screen full of what looks like the corners of codes.
        const canvas = new OffscreenCanvas(3840, 2160)
        const context = canvas.getContext('2d')!
        context.fillStyle = '#fff'
        context.fillRect(0, 0, canvas.width, canvas.height)
        for (let y = 1; y < canvas.height; y += 9) {
          for (let x = 1; x < canvas.width; x += 9) {
            context.fillStyle = '#000'
            context.fillRect(x, y, 7, 7)
            context.fillStyle = '#fff'
            context.fillRect(x + 1, y + 1, 5, 5)
            context.fillStyle = '#000'
            context.fillRect(x + 2, y + 2, 3, 3)
          }
        }
        const picture = await canvas.convertToBlob()
        const from = performance.now()
        const answer = await modules.readOnce({
          type: 'picture',
          want: 'login',
          from: 'page',
          picture,
        }, modules.PICTURE_LIMIT)
        return [answer, performance.now() - from] as const
      })
      expect(answer).toEqual({ problem: 'TimeOver' })
      expect(ms).toBeGreaterThan(4900)
      expect(ms).toBeLessThan(6000)
      // Otherwise it would go on for ever. Chrome gives a busy one two more seconds.
      await expect.poll(() => page.workers('import').length, { timeout: 10_000 }).toBe(0)
      expect(await readPicture(pngOf(LINK))).toEqual(['Northwind'])
    })

    it.each<[string, () => Uint8Array, string]>([
      [
        'a text',
        () => new TextEncoder().encode('no picture'),
        'NotRecognised',
      ],
      [
        'nothing',
        () => new Uint8Array(),
        'NotRecognised',
      ],
      [
        'SVG',
        () => new TextEncoder().encode('<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>'),
        'NotRecognised',
      ],
      [
        'a file that only starts like a picture',
        () => png(100, 100).fill(7, 40),
        'Damaged',
      ],
      [
        'a small file with a picture of 3.6 gigabytes',
        () => png(30_000, 30_000),
        'TooLarge',
      ],
      [
        'a picture that is a little too wide',
        () => png(7681, 10),
        'TooLarge',
      ],
      [
        'a file over 32 MiB',
        () => new Uint8Array(32 * 1024 ** 2 + 1),
        'TooLarge',
      ],
    ])('but not %s', async (_what, picture, problem) => {
      expect(await readPicture(picture())).toEqual({ problem })
      expect(await readPicture(png(100, 100))).toEqual([])
    })

    it('stops at once if it is told to', async () => {
      expect(await page.eval(async () => {
        const reading = modules.readOnce({
          type: 'text',
          text: new Uint8Array(),
        }, 5000, stop.signal)
        stop.abort('locked')
        return await reading.catch(reason => reason)
      })).toBe('locked')
    })

    it.each<[string, () => void, string]>([
      [
        'an error that the worker catches',
        () => {
          globalThis.createImageBitmap = () => {
            throw new WebAssembly.RuntimeError('unreachable')
          }
        },
        'Damaged',
      ],
      [
        'one that it does not',
        () => {
          globalThis.createImageBitmap = () => new Promise(() => setTimeout(() => {
            throw new Error('a crash')
          }))
        },
        'ImportStopped',
      ],
      [
        'a worker that never comes back',
        () => {
          globalThis.createImageBitmap = () => {
            while (true);
          }
        },
        'TimeOver',
      ],
    ])('goes on after %s', async (_what, sabotage, problem) => {
      const picture = pngOf(LINK)
      await page.eval((picture) => {
        // The worker waits for its job until the test has changed it.
        const RealWorker = Worker
        globalThis.Worker = class extends RealWorker {
          override postMessage(job: unknown): void {
            globalThis.Worker = RealWorker
            Object.assign(globalThis, {
              held: () => super.postMessage(job),
            })
          }
        }
        Object.assign(globalThis, {
          answer: modules.readOnce({
            type: 'picture',
            want: 'login',
            from: 'page',
            picture: Uint8Array.fromBase64(picture),
          }, 1000),
        })
      }, picture.toBase64())
      const worker = await page.worker('import')
      await worker.eval(sabotage)
      expect(await page.eval(() => {
        held()
        return (globalThis as any).answer
      })).toEqual({ problem })
      expect(await readPicture(picture)).toEqual(['Northwind'])
      // Chrome reports the crash only if the worker still lives long enough.
      const reported = await page.violations()
      expect(reported.filter(text => !text.includes('a crash'))).toEqual([])
    })

    it('without a way out', async () => {
      const web = await browser.site({ '/': 'A page' })
      // Chrome may end a worker that nothing holds.
      await page.eval(() => void Object.assign(globalThis, {
        worker: modules.workers.startWorker('import'),
      }))
      const worker = await page.worker('import')
      const ways = await worker.eval(async (url) => {
        const failed = (run: () => unknown) => new Promise(resolve => resolve(run())).then(() => false, () => true)
        const socket = () => new Promise((resolve, reject) => {
          const socket = new WebSocket(url.replace('http', 'ws'))
          socket.onopen = resolve
          socket.onerror = reject
        })
        return [
          await failed(() => fetch(url)),
          await failed(() => fetch(url, { mode: 'no-cors' })),
          await failed(socket),
          'RTCPeerConnection' in globalThis,
          'chrome' in globalThis && 'tabs' in (globalThis as any).chrome,
        ]
      }, web.url('/'))
      expect(ways).toEqual([
        true,
        true,
        true,
        false,
        false,
      ])
      const { exceptionDetails } = await worker.send('Runtime.evaluate', {
        expression: `import(${JSON.stringify(web.url('/'))})`,
        awaitPromise: true,
      })
      expect(exceptionDetails.exception.description).toContain('TypeError')
      expect(web.requests).toEqual([])
      const violations = await page.violations()
      expect(violations.length).toBeGreaterThan(0)
      for (const violation of violations)
        expect(violation).toMatch(/Content Security Policy|violates|Refused/)
    })

    describe('the files of other apps', () => {
      const file = (name: string) =>
        new Uint8Array(readFileSync(new URL(`../../../crates/y3p-import/tests/files/${name}`, import.meta.url)))
      const cafe = 'Caf\u00E9 au lait '

      async function readFile(bytes: Uint8Array, password: string | null): Promise<Read> {
        return await page.eval(async (bytes, password) => await modules.readOnce({
          type: 'file',
          file: new Blob([
            Uint8Array.fromBase64(bytes),
          ]),
          password: password === null
            ? null
            : new TextEncoder().encode(password),
        }, modules.FILE_LIMIT), bytes.toBase64(), password)
      }

      it('wipes both secrets of a passkey when the user leaves the review', async () => {
        await page.eval(() => {
          globalThis.vaults = modules.openVaults()
        })
        await ready(page)
        const number = await create(page, 'Home')
        expect(await page.eval(async (bytes, number) => {
          const read = await modules.readOnce({
            type: 'file',
            file: new Blob([
              Uint8Array.fromBase64(bytes),
            ]),
            password: null,
          }, modules.FILE_LIMIT)
          if ('problem' in read)
            throw new Error(read.problem)
          const { privateKey, prfSecret } = read.found.entries[0]!.extra!.passkey!
          const list = modules.review(vaults, number, read.found)
          const held = () => [
            privateKey.some(Boolean),
            prfSecret!.some(Boolean),
          ]
          const before = held()
          list.giveUp()
          return [
            before,
            held(),
          ]
        }, file('y3p-passkey.json').toBase64(), number)).toEqual([
          [true, true],
          [false, false],
        ])
      })

      it.each<[string, string | null]>([
        ['twofas-schema-1.2fas', null],
        ['twofas-schema-2.2fas', null],
        ['twofas-schema-3.2fas', null],
        ['twofas-schema-4.2fas', null],
        ['twofas-android-password.2fas', cafe],
        ['twofas-ios-password.2fas', 'correct horse'],
        ['authenticator-8.0.2.txt', null],
        ['authenticator-8.0.2.json', null],
        ['authenticator-8.0.2-password.json', cafe],
        ['authenticator-6.3.5-password.json', cafe],
        ['authenticator-5.3.2-password.json', cafe],
        ['authenticator-two-passwords.json', 'synthetic-password-a'],
      ])('%s', async (name, password) => {
        const bytes = file(name)
        const importer = await loadImport()
        // The package has tests of what is in them. Here it must be the same.
        const found: Found = importer.readFile(bytes, password === null
          ? null
          : new TextEncoder().encode(password))
        expect(found.entries.length).toBeGreaterThan(0)
        expect(await readFile(bytes, password)).toEqual(JSON.parse(JSON.stringify({ found })))
        if (password !== null) {
          expect(await readFile(bytes, null)).toEqual({ problem: 'NeedsPassword' })
          expect(await readFile(bytes, 'wrong')).toEqual({ problem: 'WrongPassword' })
        }
      })
    })

    it('no file that is gone', async () => {
      const folder = mkdtempSync(path.join(tmpdir(), 'y3p-file-'))
      const name = path.join(folder, 'backup.txt')
      writeFileSync(name, LINK.text)
      await page.eval(() => {
        const input = document.createElement('input')
        input.type = 'file'
        document.body.append(input)
      })
      const { root } = await page.send('DOM.getDocument')
      const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector: 'input' })
      await page.send('DOM.setFileInputFiles', {
        nodeId,
        files: [name],
      })
      const readIt = () => page.eval(async () => {
        const [file] = document.querySelector('input')!.files!
        const read = await modules.readOnce({
          type: 'file',
          file: file!,
          password: null,
        }, modules.FILE_LIMIT)
        return 'found' in read
          ? read.found.entries.length
          : read.problem
      })
      expect(await readIt()).toBe(1)
      rmSync(folder, { recursive: true })
      expect(await readIt()).toBe('FileUnreadable')
    })

    it('a setup link', async () => {
      expect(await page.eval(async (link) => {
        const read = await modules.readOnce({
          type: 'text',
          text: new TextEncoder().encode(link),
        }, modules.PICTURE_LIMIT)
        return 'found' in read && new TextDecoder().decode(read.found.entries[0]!.account!)
      }, LINK.text)).toBe('alex@mail.example')
    })
  })

  describe('hands a picture to the full page', () => {
    /** The full page, which takes pictures from now on. */
    async function receiving(page: Page, hash = ''): Promise<Page> {
      await withModules(page)
      await page.eval((hash) => {
        // In place of the app, which would take them too
        const app = document.querySelector('#app') as { __vue_app__?: { unmount: () => void } } | null
        app?.__vue_app__?.unmount()
        if (hash)
          history.replaceState(null, '', hash)
        Object.assign(globalThis, {
          states: [],
          stop: new AbortController(),
          vaults: modules.openVaults(),
        })
        modules.receivePictures(vaults, state => states.push(state), stop.signal)
      }, hash)
      return page
    }

    const statesOf = (page: Page) => page.eval(() => states.map(state => state.state === 'here'
      ? `${state.state}, ${state.purpose}`
      : state.state))
    const isInFront = (page: Page) => page.eval(() => document.visibilityState === 'visible')
    const fullPages = async () => {
      const { targetInfos } = await browser.send('Target.getTargets')
      return targetInfos.filter(({ url }: any) => url.startsWith(browser.url('vault.html'))).length
    }

    /** The full page that the popup opened. */
    async function newPage(): Promise<Page> {
      const page = await browser.opened('test.html')
      opened.push(page)
      return page
    }

    /** Without waiting: the popup is gone before it could answer. */
    async function send(popup: Page): Promise<void> {
      await popup.eval(() => void modules.handOver(new Uint8Array(100).fill(1), 'box'))
    }

    it('that it opens behind the tab', async () => {
      const web = await site(body(svg(EXPORT)))
      await mayCapture()
      const popup = await popupOn(web)
      await popup.eval(() => void modules.capture())
      const page = await receiving(await newPage())
      await popup.closed()
      await expect.poll(() => isInFront(page)).toBe(true)
      expect(await statesOf(page)).toEqual(['waiting', 'here, export'])
      // The id was in the address only until it was read.
      expect(await page.eval(() => location.href)).toBe(browser.url('test.html'))

      const part = await page.eval(async () => {
        const state = states[1]!
        if (state.state !== 'here')
          throw new Error(state.state)
        const answer = await modules.readOnce({
          type: 'picture',
          want: 'login',
          from: 'page',
          picture: state.picture,
        }, modules.PICTURE_LIMIT)
        state.drop()
        return {
          part: 'codes' in answer && 'found' in answer.codes[0]! && answer.codes[0].found.part,
          isWiped: state.picture.length > 0 && state.picture.every(byte => byte === 0),
        }
      })
      expect(part).toEqual({
        part: { export: 1234, index: 0, count: 2 },
        isWiped: true,
      })
    })

    it('that is open, for a box', async () => {
      const page = await receiving(await open('vault.html'))
      const other = await receiving(await open('vault.html'))
      const web = await site(body())
      expect(await isInFront(page)).toBe(false)
      const popup = await popupOn(web)
      await send(popup)
      await popup.closed()
      expect(await fullPages()).toBe(2)
      const pages = [page, other]
      await expect.poll(async () => (await Promise.all(pages.map(isInFront))).filter(Boolean).length).toBe(1)
      expect((await Promise.all(pages.map(statesOf))).flat()).toEqual(['here, box'])
    })

    it('that is open in another window', async () => {
      const page = await receiving(await open('vault.html'))
      await page.eval(async () => {
        const { id } = (await chrome.tabs.getCurrent())!
        await chrome.windows.create({ tabId: id, focused: false })
      })
      const popup = await popupOn(await site(body()))
      await send(popup)
      await popup.closed()
      expect(await fullPages()).toBe(1)
      expect(await statesOf(page)).toEqual(['here, box'])
      expect(await page.eval(async () => (await chrome.windows.getLastFocused()).id === (await chrome.windows.getCurrent()).id)).toBe(true)
    })

    it.each(['frozen', 'discarded'])('but not one that is %s', async (how) => {
      const old = await receiving(await open('vault.html'))
      const web = await site(body())
      if (how === 'frozen') {
        await browser.freeze(old)
      }
      else {
        const helper = await open('test.html')
        await helper.eval(async () => {
          const tabs = await chrome.tabs.query({
            url: chrome.runtime.getURL('vault.html'),
          })
          await chrome.tabs.discard(tabs[0]!.id!)
        })
        await helper.close()
      }
      const popup = await popupOn(web)
      await send(popup)
      const page = await receiving(await newPage())
      await popup.closed()
      await expect.poll(() => isInFront(page)).toBe(true)
      expect(await statesOf(page)).toEqual(['waiting', 'here, box'])
    })

    it('or says that none took it, and stays', async () => {
      const popup = await popupOn(await site(body(svg(EXPORT))))
      await watchPicture(popup)
      await mayCapture()
      // The new page has nothing that takes pictures.
      expect(await popup.eval(() => modules.capture())).toEqual({ state: 'noPage' })
      expect(await isTakenWiped(popup)).toBe(true)
      expect(await popup.isOpen()).toBe(true)
      await popup.close()
      await newPage()
    })

    it.each([0, 500])('not if it is told to stop after %d ms', async (ms) => {
      // At once while it asks an open page, or later while it waits for the new one
      if (ms === 0)
        await receiving(await open('vault.html'))
      const popup = await popupOn(await site(body()))
      expect(await popup.eval(async (ms) => {
        const stop = new AbortController()
        const given = modules.handOver(new Uint8Array(100), 'box', stop.signal)
        if (ms)
          await new Promise(resolve => setTimeout(resolve, ms))
        stop.abort('locked')
        return await given.catch(reason => reason)
      }, ms)).toBe('locked')
      expect(await popup.isOpen()).toBe(true)
      if (ms === 0)
        expect(await statesOf(opened[0]!)).toEqual([])
      else
        await newPage()
      await popup.close()
    })

    /** Hands a picture to an open page without the popup, and gives how far the page went. */
    async function offer(until: number): Promise<string[]> {
      const app = await open('test.html')
      return await app.eval(async (until) => {
        const answers: string[] = []
        const one = new BroadcastChannel('picture-invented')
        one.onmessage = ({ data }) => answers.push(data)
        const [tab] = await chrome.tabs.query({
          url: chrome.runtime.getURL('vault.html'),
        })
        new BroadcastChannel('pictures').postMessage({ id: 'invented', tab: tab!.id })
        await new Promise(resolve => setTimeout(resolve, 300))
        one.postMessage({
          purpose: 'box',
          picture: new Uint8Array(100).fill(1),
          until,
        })
        await new Promise(resolve => setTimeout(resolve, 300))
        return answers
      }, until)
    }

    it('which takes none that comes too late, as after a sleep', async () => {
      const page = await receiving(await open('vault.html'))
      expect(await offer(Date.now() + 5000)).toEqual(['ready', 'got'])
      expect(await statesOf(page)).toEqual(['here, box'])
      await page.eval(() => {
        globalThis.BroadcastChannel = class extends BroadcastChannel {
          constructor(name: string) {
            super(name)
            this.addEventListener('message', ({ data }) => Object.assign(globalThis, { refused: data.picture }))
          }
        }
      })
      expect(await offer(Date.now())).toEqual(['ready'])
      expect(await statesOf(page)).toEqual(['here, box'])
      expect(await page.eval(() => refused.length === 100 && refused.every(byte => byte === 0))).toBe(true)
      await page.eval(() => stop.abort())
      expect(await offer(Date.now() + 5000)).toEqual([])
    })

    it('which says so if none comes', async () => {
      const page = await receiving(await open('vault.html'), '#picture=an-invented-id')
      expect(await statesOf(page)).toEqual(['waiting'])
      await expect.poll(() => statesOf(page), { timeout: 12_000 }).toEqual(['waiting', 'missing'])
    })

    it('which does not say so if another attempt brought one', async () => {
      const page = await open('vault.html')
      await page.eval(() => {
        const real = setTimeout
        globalThis.setTimeout = ((run: () => void, ms: number) => {
          if (ms === 10_000 && !('after10Seconds' in globalThis))
            Object.assign(globalThis, { after10Seconds: run })
          return real(run, ms)
        }) as typeof setTimeout
      })
      await receiving(page, '#picture=an-invented-id')
      const popup = await popupOn(await site(body()))
      await send(popup)
      await popup.closed()
      expect(await statesOf(page)).toEqual(['waiting', 'here, box'])
      await page.eval(() => after10Seconds())
      expect(await statesOf(page)).toEqual(['waiting', 'here, box'])
    })

    it.each([
      'signal',
      'another picture',
      '3 minutes',
      'a vault that locks',
    ])('which wipes it after: %s', async (why) => {
      const page = await receiving(await open('vault.html'))
      await page.eval(() => {
        const real = setTimeout
        globalThis.setTimeout = ((run: () => void, ms: number) => {
          if (ms === 180_000)
            Object.assign(globalThis, { after3Minutes: run })
          return real(run, ms)
        }) as typeof setTimeout
      })
      await expect.poll(() => page.eval(() => vaults.isReady.value)).toBe(true)
      const numbers = why === 'a vault that locks'
        ? [await create(page, 'Home'), await create(page, 'Work')]
        : []
      const web = await site(body())
      const isWiped = () => page.eval(() => states.flatMap(state => state.state === 'here'
        ? state.picture.every(byte => byte === 0)
        : []))
      const popup = await popupOn(web)
      await send(popup)
      await popup.closed()
      expect(await isWiped()).toEqual([false])
      if (why === 'signal') {
        await page.eval(() => stop.abort())
        expect(await isWiped()).toEqual([true])
        expect(await statesOf(page)).toEqual(['here, box'])
      }
      else if (why === 'another picture') {
        await browser.send('Target.activateTarget', { targetId: web.targetId })
        const next = await popupOn(web)
        await send(next)
        await next.closed()
        expect(await isWiped()).toEqual([true, false])
        expect(await statesOf(page)).toEqual(['here, box', 'here, box'])
      }
      else if (why === 'a vault that locks') {
        const lock = (number: number) => page.eval((number) => {
          void vaults.lock(number)
          // In the same handler, because a frozen page may have no other
          return states.length
        }, number)
        expect(await lock(numbers[0]!)).toBe(2)
        expect(await isWiped()).toEqual([true])
        // It is not said again, and the next picture comes as before.
        expect(await lock(numbers[1]!)).toBe(2)
        await browser.send('Target.activateTarget', { targetId: web.targetId })
        const next = await popupOn(web)
        await send(next)
        await next.closed()
        expect(await statesOf(page)).toEqual(['here, box', 'dropped', 'here, box'])
      }
      else {
        await page.eval(() => after3Minutes())
        expect(await statesOf(page)).toEqual(['here, box', 'dropped'])
        expect(await isWiped()).toEqual([true])
      }
    })
  })
})
