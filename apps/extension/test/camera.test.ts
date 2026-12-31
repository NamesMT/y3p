import type { CameraEnd } from '@local/app/import/camera'
import type { Parts } from '@local/app/import/parts'
import type { Browser, Page } from '@local/browser-tests'
import type { Code } from './codes'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { both, COUNTER_LINK, EXPORT, filmOf, KIT, LINK, OTHER_KIT, PARTS, pngOf, WEBSITE } from './codes'
import { create, PASSWORD, ready, unlock } from './vault-help'

// Chrome's simulated camera shows a film with codes. A real one was never tried here.

/** What the tests keep in the page. */
declare const streams: MediaStream[]
declare const asked: MediaStreamConstraints[]
declare const stop: AbortController
declare const letIn: () => void
declare const seen: string[]
declare let ended: Promise<CameraEnd | string>

let browser: Browser
let folder: string
let page: Page

/** Says yes for the user when Chrome asks for the camera. */
const YES = '--use-fake-ui-for-media-stream'

/** `null`: the camera sees an empty table. */
async function start(film: (Code | null)[]): Promise<void> {
  folder = mkdtempSync(path.join(tmpdir(), 'y3p-film-'))
  const file = path.join(folder, 'film.y4m')
  writeFileSync(file, filmOf(film))
  browser = await launch({
    extension: 'test',
    chrome: 'current',
    args: [YES, '--use-fake-device-for-media-stream', `--use-file-for-fake-video-capture=${file}`],
  })
}

async function end(): Promise<void> {
  await browser?.close()
  rmSync(folder, { recursive: true, force: true })
}

async function openPage(): Promise<void> {
  page = await browser.page('test.html')
  await expect.poll(() => page.eval(() => 'modules' in globalThis), { timeout: 5000 }).toBe(true)
  await page.eval(() => {
    Object.assign(globalThis, {
      streams: [],
      asked: [],
      seen: [],
      stop: new AbortController(),
    })
    const { mediaDevices } = navigator
    const real = mediaDevices.getUserMedia.bind(mediaDevices)
    mediaDevices.getUserMedia = async (wish) => {
      asked.push(wish!)
      const stream = await real(wish)
      streams.push(stream)
      return stream
    }
  })
}

/** Each camera that was opened, and whether it is on. */
const cameras = () => page.eval(() => streams.map(stream => stream.getTracks().map(track => track.readyState).join()))

/** Starts to scan until something is found, without waiting for the end. */
async function scan(): Promise<void> {
  await page.eval(() => {
    ended = modules.camera('login', () => seen.push('on'), (codes) => {
      seen.push(...codes.map(code => 'found' in code
        ? new TextDecoder().decode(code.found.entries[0]?.name)
        : code.problem))
      return codes.some(code => 'found' in code)
    }, stop.signal).catch(reason => `threw ${reason}`)
  })
}

/** The same, but before the first worker gets its first frame, the test changes something in it. */
async function scanWith(change: () => void): Promise<void> {
  await page.eval(() => {
    const { postMessage } = Worker.prototype
    let count = 0
    Worker.prototype.postMessage = function (job: any, transfer: any) {
      if (job.type === 'load')
        seen.push(`worker ${++count}`)
      if (job.type === 'frame' && !('letIn' in globalThis)) {
        Object.assign(globalThis, {
          letIn: () => postMessage.call(this, job, transfer),
        })
      }
      else {
        postMessage.call(this, job, transfer)
      }
    }
    // The limit of that frame would end before the test has done it.
    const real = setTimeout
    globalThis.setTimeout = ((run: () => void, ms: number, ...rest: []) =>
      real(run, ms === 1000 && !('letIn' in globalThis)
        ? 3000
        : ms, ...rest)) as typeof setTimeout
  })
  await scan()
  await expect.poll(() => page.eval(() => 'letIn' in globalThis)).toBe(true)
  const worker = await page.worker('import')
  await worker.eval(change)
  await page.eval(() => letIn())
}

const theEnd = () => page.eval(() => ended)
const isOn = () => expect.poll(() => page.eval(() => seen.length)).toBe(1)

/** Another tab comes to the front. */
async function hide(): Promise<Page> {
  const other = await browser.page('about:blank')
  await expect.poll(() => page.eval(() => document.hidden)).toBe(true)
  return other
}

afterEach(() => page.close())

describe('a camera that sees a setup code', () => {
  beforeAll(() => start([LINK, null]))
  beforeEach(openPage)
  afterAll(end)

  it('reads it and stops', async () => {
    await scan()
    expect(await theEnd()).toBe('read')
    expect(await page.eval(() => seen)).toEqual(['on', 'Northwind'])
    expect(await cameras()).toEqual(['ended'])
    expect(await page.eval(() => asked)).toEqual([
      {
        video: {
          width: { ideal: 1920 },
          height: { ideal: 1080 },
          frameRate: { ideal: 15 },
          facingMode: 'environment',
        },
      },
    ])
  })

  it('gives a code once, also if it cannot be read for a moment', async () => {
    await page.eval(() => {
      ended = modules.camera('login', () => {}, (codes) => {
        seen.push(...codes.map(code => String('found' in code)))
        return false
      }, stop.signal).catch(reason => `threw ${reason}`)
    })
    await expect.poll(() => page.eval(() => seen.length)).toBe(1)
    // The film has shown the empty table by then, and the code again.
    await new Promise(resolve => setTimeout(resolve, 2500))
    expect(await page.eval(() => seen)).toEqual(['true'])
    await page.eval(() => stop.abort('done'))
    expect(await theEnd()).toBe('threw done')
  })

  it('is no recovery kit, and says so without what is in it', async () => {
    await page.eval(() => {
      ended = modules.readKitCamera(() => {}, () => seen.push('refused'), stop.signal)
        .then(read => JSON.stringify(read), reason => `threw ${reason}`)
    })
    await expect.poll(() => page.eval(() => seen)).toEqual(['refused'])
    await page.eval(() => stop.abort('done'))
    expect(await theEnd()).toBe('threw done')
    expect(await cameras()).toEqual(['ended'])
  })

  it.each<[string, () => void]>([
    [
      'never comes back',
      () => {
        VideoFrame.prototype.copyTo = () => {
          while (true);
        }
      },
    ],
    [
      'fails',
      () => {
        VideoFrame.prototype.copyTo = () => {
          throw new WebAssembly.RuntimeError('unreachable')
        }
      },
    ],
    [
      'crashes',
      () => {
        VideoFrame.prototype.copyTo = () => new Promise(() => setTimeout(() => {
          throw new Error('a crash')
        }))
      },
    ],
  ])('is read by a new worker if the first one %s', async (_what, sabotage) => {
    await scanWith(sabotage)
    expect(await theEnd()).toBe('read')
    expect((await page.eval(() => seen)).toSorted()).toEqual([
      'Northwind',
      'on',
      'worker 1',
      'worker 2',
    ])
    // Chrome reports the crash only if the worker still lives long enough.
    const reported = await page.violations()
    expect(reported.filter(text => !text.includes('a crash'))).toEqual([])
  })

  it('is read too if Chrome does not say how its pixels lie', async () => {
    await scanWith(() => {
      Object.defineProperty(VideoFrame.prototype, 'format', { value: null })
      VideoFrame.prototype.copyTo = () => Promise.reject(new Error('not used'))
    })
    expect(await theEnd()).toBe('read')
    expect(await page.eval(() => seen)).not.toContain('worker 2')
  })

  it('says so if no worker starts', async () => {
    await page.eval(() => {
      const { postMessage } = Worker.prototype
      Worker.prototype.postMessage = function () {
        postMessage.call(this, { type: 'text', text: 'no bytes' })
      }
    })
    await scan()
    expect(await theEnd()).toBe('failed')
    expect(await cameras()).toEqual(['ended'])
  })
})

describe('a camera that sees no code', () => {
  beforeAll(() => start([null]))
  beforeEach(openPage)
  afterAll(end)

  it('stops with the signal: Stop, leaving the page and locking', async () => {
    await scan()
    await isOn()
    expect(await cameras()).toEqual(['live'])
    expect(await page.eval(() => {
      stop.abort('locked')
      return new Promise(resolve => setTimeout(() => resolve(streams[0]!.active)))
    })).toBe(false)
    expect(await theEnd()).toBe('threw locked')
    expect(await page.eval(() => seen)).toEqual(['on'])
  })

  it('stops when the vault for the codes locks, not with another one', async () => {
    await page.eval(() => {
      globalThis.vaults = modules.openVaults()
    })
    await ready(page)
    const [home, work] = [await create(page, 'Home'), await create(page, 'Work')]
    await page.eval((number) => {
      Object.assign(globalThis, {
        stop: modules.untilLocked(vaults, number),
      })
    }, home)
    await scan()
    await isOn()
    const lock = (number: number) => page.eval((number) => {
      void vaults.lock(number)
      return streams[0]!.active
    }, number)
    expect(await lock(work)).toBe(true)
    await lock(home)
    expect(await theEnd()).toContain('threw')
    expect(await cameras()).toEqual(['ended'])

    // Nor does it start for a vault that is locked.
    await page.eval((number) => {
      Object.assign(globalThis, {
        stop: modules.untilLocked(vaults, number),
      })
    }, home)
    await scan()
    expect(await theEnd()).toContain('threw')
    expect(await page.eval(() => asked.length)).toBe(1)
    expect(await unlock(page, home)).toEqual({ type: 'open' })
  })

  it('stops if another tab comes to the front, and starts again', async () => {
    await scan()
    await isOn()
    const other = await hide()
    expect(await theEnd()).toBe('stopped')
    expect(await cameras()).toEqual(['ended'])
    await other.close()
    await expect.poll(() => page.eval(() => document.hidden)).toBe(false)
    await scan()
    await expect.poll(cameras).toEqual(['ended', 'live'])
    await page.eval(() => stop.abort())
  })

  it('stops if the camera is gone', async () => {
    await scan()
    await isOn()
    // What Chrome does when somebody pulls the plug
    await page.eval(() => streams[0]!.getTracks()[0]!.dispatchEvent(new Event('ended')))
    expect(await theEnd()).toBe('stopped')
  })

  it('does not start with a signal that is over', async () => {
    await page.eval(() => stop.abort('locked'))
    await scan()
    expect(await theEnd()).toBe('threw locked')
    expect(await page.eval(() => asked)).toEqual([])
  })

  describe('while Chrome asks', () => {
    beforeEach(async () => {
      await page.eval(() => {
        // The user says yes when the test says so.
        const { mediaDevices } = navigator
        const real = mediaDevices.getUserMedia
        mediaDevices.getUserMedia = async (wish) => {
          await new Promise<void>(resolve => Object.assign(globalThis, { letIn: resolve }))
          return await real(wish)
        }
      })
      await scan()
    })

    it('does not start if the tab is hidden then', async () => {
      const other = await hide()
      await page.eval(() => letIn())
      expect(await theEnd()).toBe('stopped')
      expect(await cameras()).toEqual(['ended'])
      expect(await page.eval(() => seen)).toEqual([])
      await other.close()
    })

    it('stops at once with the signal, and turns off the camera that comes later', async () => {
      await page.eval(() => stop.abort('locked'))
      expect(await theEnd()).toBe('threw locked')
      await page.eval(() => letIn())
      await expect.poll(cameras).toEqual(['ended'])
      expect(await page.eval(() => seen)).toEqual([])
    })
  })

  it.each([
    ['NotReadableError', 'inUse'],
    ['AbortError', 'inUse'],
    ['NotFoundError', 'none'],
    ['NotAllowedError', 'refused'],
  ])('says why it did not start: %s', async (name, why) => {
    await page.eval((name) => {
      navigator.mediaDevices.getUserMedia = async () => {
        throw new DOMException('invented', name)
      }
    }, name)
    await scan()
    expect(await theEnd()).toBe(why)
  })
})

describe('a camera that sees three parts of an export', () => {
  // Out of order, one again, and between them what does not belong there
  beforeAll(() => start([
    PARTS[1],
    EXPORT,
    PARTS[1],
    WEBSITE,
    PARTS[2],
    COUNTER_LINK,
    KIT,
    null,
    PARTS[0],
  ]))
  beforeEach(openPage)
  afterAll(end)

  it('joins them, and refuses the rest', async () => {
    expect(await page.eval(async () => {
      const text = (bytes: Uint8Array | null) => new TextDecoder().decode(bytes ?? new Uint8Array())
      const said = new Set<string>()
      let parts: Parts = []
      const end = await modules.camera('login', () => {}, (codes) => {
        for (const code of codes) {
          if ('problem' in code) {
            said.add(code.problem)
          }
          else if (code.found.part) {
            const joined = modules.joinParts(parts, code.found)
            if (typeof joined === 'string')
              said.add(joined)
            else
              parts = joined
          }
          else {
            said.add(code.found.refused[0]!.reason)
          }
        }
        // The film starts again, so a frame that was missed comes back.
        return parts.length === parts[0]?.part.count && said.size === 5
      }, stop.signal)
      const { entries, refused } = modules.foundIn(parts)
      return {
        end,
        said: [...said].sort(),
        parts: modules.partsOf(parts),
        entries: entries.map(({ name, account }) => `${text(name)}, ${text(account)}`),
        refused: refused.map(({ position, name, reason }) => `${position}, ${text(name)}, ${reason}`),
      }
    })).toEqual({
      end: 'read',
      said: [
        'NotRecognised',
        'RecoveryKit',
        'counter',
        'otherExport',
        'repeated',
      ],
      parts: {
        scanned: [1, 2, 3],
        count: 3,
      },
      entries: [
        'Northwind, alex',
        'Shop, minh',
        'Post, alex',
        'Library, minh',
      ],
      refused: ['3, Bank, counter'],
    })
    expect(await cameras()).toEqual(['ended'])
  })
})

describe('a recovery kit', () => {
  beforeAll(() => start([WEBSITE, KIT]))
  beforeEach(openPage)
  afterAll(end)

  /** What the core says of the bytes, in a worker as in the extension. */
  async function kindOf(kit: string): Promise<string> {
    await page.eval(() => {
      modules.startTestWorker()
    })
    const worker = await page.worker('tests')
    await expect.poll(() => worker.eval(() => 'workerModules' in globalThis)).toBe(true)
    return await worker.eval(async (kit) => {
      const core = await workerModules.core.loadCore()
      return core.readKit(Uint8Array.fromBase64(kit))
    }, kit)
  }

  it('is read by the camera', async () => {
    const read = await page.eval(async () => {
      const read = await modules.readKitCamera(() => {}, () => seen.push('refused'), stop.signal)
      return 'kit' in read
        ? read.kit.toBase64()
        : read.end
    })
    expect(await kindOf(read)).toBe('normal')
    expect(await cameras()).toEqual(['ended'])
  })

  it('may not come before the camera could start', async () => {
    await page.eval(() => {
      navigator.mediaDevices.getUserMedia = async () => {
        throw new DOMException('invented', 'NotFoundError')
      }
    })
    expect(await page.eval(() => modules.readKitCamera(() => {}, () => {}, stop.signal))).toEqual({ end: 'none' })
  })

  async function readPicture(picture: Uint8Array): Promise<string> {
    return await page.eval(async (picture) => {
      const read = await modules.readKitPicture(new Blob([
        Uint8Array.fromBase64(picture),
      ]), stop.signal)
      return 'kit' in read
        ? read.kit.toBase64()
        : read.problem
    }, picture.toBase64())
  }

  it('is read from a picture', async () => {
    expect(await kindOf(await readPicture(pngOf(KIT)))).toBe('normal')
  })

  it('opens a vault, with the password too if it is a strict one', async () => {
    await page.eval(() => {
      modules.startTestWorker()
    })
    const worker = await page.worker('tests')
    await expect.poll(() => worker.eval(() => 'workerModules' in globalThis)).toBe(true)
    await worker.eval(() => workerModules.store.open())
    const made = await worker.eval(async (password) => {
      const core = await workerModules.core.loadCore()
      return await Promise.all((['normal', 'strict'] as const).map(async (kind) => {
        const { number, code } = await workerModules.store.createWithKit(kind, password)
        const { size, dark } = core.drawKit(workerModules.core.toUtf8(code))
        return {
          number,
          code,
          size,
          dark: [...dark],
        }
      }))
    }, PASSWORD)
    await page.eval(() => {
      globalThis.vaults = modules.openVaults()
    })
    await ready(page)

    /** As the page does: a copy first, and with the password if the worker asks for it. */
    const openWith = async ({ number, code, size, dark }: typeof made[number]) => {
      const squares = new Uint8Array(Math.ceil(size * size / 8))
      dark.forEach((square, at) => squares[at >> 3]! |= square * 128 >> at % 8)
      return await page.eval(async ({ number, picture, password }) => {
        const read = await modules.readKitPicture(new Blob([
          Uint8Array.fromBase64(picture),
        ]))
        if (!('kit' in read))
          return read.problem
        const first = await vaults.unlock(number, {
          kit: read.kit.slice(),
        }, 30).catch(({ code }) => code)
        if (first !== 'InvalidValue')
          return first
        const second = await vaults.unlock(number, {
          ...read,
          password: modules.toUtf8(password),
        }, 30)
        return { ...second, first, left: read.kit.length }
      }, {
        number,
        picture: pngOf({
          text: code,
          size,
          squares: squares.toBase64(),
        }).toBase64(),
        password: PASSWORD,
      })
    }
    expect(await openWith(made[0]!)).toEqual({ type: 'newPassword' })
    // It was given away.
    expect(await openWith(made[1]!)).toEqual({ type: 'open', first: 'InvalidValue', left: 0 })
  })

  it.each<[string, Uint8Array, string]>([
    [
      'a login code',
      pngOf(LINK),
      'NotKit',
    ],
    [
      'a website',
      pngOf(WEBSITE),
      'NotKit',
    ],
    [
      'a file',
      new Uint8Array(100),
      'NotRecognised',
    ],
  ])('is not %s', async (_what, picture, problem) => {
    expect(await readPicture(picture)).toBe(problem)
  })

  it('is not an empty picture', async () => {
    const empty = await page.eval(async () => {
      const canvas = new OffscreenCanvas(200, 200)
      canvas.getContext('2d')
      const picture = await canvas.convertToBlob()
      return new Uint8Array(await picture.arrayBuffer()).toBase64()
    })
    expect(await readPicture(Uint8Array.fromBase64(empty))).toBe('NoCode')
  })
})

describe('two recovery kits at once', () => {
  beforeAll(() => start([
    both(KIT, OTHER_KIT),
  ]))
  beforeEach(openPage)
  afterAll(end)

  it.each(['camera', 'picture'])('leave the bytes of only one in the page: %s', async (from) => {
    const { given, kept } = await page.eval(async ({ from, picture }) => {
      // Every kit that comes out of a worker
      const kits: Uint8Array[] = []
      globalThis.Worker = class extends Worker {
        constructor(url: string | URL, options?: WorkerOptions) {
          super(url, options)
          this.addEventListener('message', ({ data }) => {
            for (const code of data.codes) {
              if ('kit' in code)
                kits.push(code.kit)
            }
          })
        }
      }
      const read = from === 'camera'
        ? await modules.readKitCamera(() => {}, () => {}, stop.signal)
        : await modules.readKitPicture(new Blob([
            Uint8Array.fromBase64(picture),
          ]))
      const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes)
      return {
        given: 'kit' in read && text(read.kit),
        kept: kits.map(text),
      }
    }, {
      from,
      picture: pngOf(both(KIT, OTHER_KIT)).toBase64(),
    })
    expect([KIT.text, OTHER_KIT.text]).toContain(given)
    expect(kept.toSorted()).toEqual([
      '\0'.repeat(KIT.text.length),
      given,
    ])
  })
})

describe.each<[string, string[], string]>([
  [
    'the user refuses',
    ['--deny-permission-prompts', '--use-fake-device-for-media-stream'],
    'refused',
  ],
  [
    'there is no camera',
    [YES, '--use-fake-device-for-media-stream=device-count=0'],
    'none',
  ],
])('if %s', (_what, args, why) => {
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: 'current', args })
  })
  beforeEach(openPage)
  afterAll(() => browser?.close())

  it('says so', async () => {
    await scan()
    expect(await theEnd()).toBe(why)
    expect(await page.eval(() => seen)).toEqual([])
  })
})
