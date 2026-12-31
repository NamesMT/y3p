import type { Browser, Page } from '@local/browser-tests'
import type { Box } from '../src/index'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { focused, inLook, settle, start } from './helpers'

// Scanning and import, on the page `dev/import.html`.

let browser: Browser
let page: Page
beforeAll(async () => {
  browser = await start()
  page = await browser.page(inLook('import.html'))
})
afterAll(() => browser?.close())

async function show(screen: string, on = page): Promise<void> {
  // Another test may have had a page of its own. Behind it, nothing is drawn.
  await on.send('Page.bringToFront')
  await on.eval((screen) => {
    const { events, show } = globalThis as any
    events.length = 0
    show(screen)
    return new Promise<void>(resolve => requestAnimationFrame(() => setTimeout(resolve)))
  }, screen)
}
const give = (props: object) => page.eval(props => (globalThis as any).give(props), props)
const events = (on = page): Promise<[string, any][]> => on.eval(() => JSON.parse(JSON.stringify((globalThis as any).events)))
const lastBox = async (on = page): Promise<Box> => (await events(on)).findLast(([name]) => name === 'read')![1]
/** With the lines as they stand on the screen */
// eslint-disable-next-line unicorn/prefer-dom-node-text-content
const text = (selector = 'main') => page.eval(selector => document.querySelector<HTMLElement>(selector)?.innerText.replaceAll(/[\u2068\u2069]/g, '') ?? null, selector)
const spoken = () => page.eval(() => document.querySelector('[aria-live]')!.textContent)
/** Clicks on the button with this text. */
async function press(name: string): Promise<void> {
  const found = await page.eval((name) => {
    const button = [
      ...document.querySelectorAll('button'),
    ].find(({ textContent }) => textContent.trim() === name)
    document.querySelector('[data-pressed]')?.removeAttribute('data-pressed')
    button?.setAttribute('data-pressed', '')
    return !!button
  }, name)
  expect(found, name).toBe(true)
  await page.click('[data-pressed]')
}

describe('scanning the page', () => {
  it('says to zoom in before it speaks of the box', async () => {
    await show('page-nothing')
    const said = await text()
    expect(said).toContain('Zoom in')
    expect(said!.indexOf('Scan again')).toBeLessThan(said!.indexOf('Draw a box'))
    await press('Scan again')
    await press('Draw a box around it')
    await press('Use the camera')
    expect((await events()).map(([name]) => name)).toEqual(['again', 'draw', 'camera'])
  })

  it.each(['kit', 'noAccess'])('offers no box where it cannot help: %s', async (problem) => {
    await show(`page-${problem}`)
    expect(await text()).not.toContain('Draw a box')
  })

  it('refuses a recovery kit in the words of the design', async () => {
    await show('page-kit')
    expect(await text()).toContain('This is a recovery kit, not a login code.')
    expect(await spoken()).toContain('This is a recovery kit, not a login code.')
  })

  it('lets the user pick one of several, and not one that is no setup code', async () => {
    await show('pick')
    expect(await page.eval(() => document.querySelectorAll('main ul:first-of-type button').length)).toBe(3)
    expect(await text()).toContain('This QR code is not a login code')
    expect(await focused(page)).toBe('4 QR codes found')
    await page.key('Tab')
    await page.key('Tab')
    await page.key('Enter')
    expect(await events()).toEqual([
      ['pick', 1],
    ])
  })
})

describe('the box', () => {
  const mouse = (type: string, x: number, y: number, on = page) => on.send('Input.dispatchMouseEvent', {
    type,
    x,
    y,
    button: 'left',
    buttons: type === 'mouseReleased'
      ? 0
      : 1,
    clickCount: 1,
  })
  async function drag(from: [number, number], to: [number, number], on = page): Promise<void> {
    await mouse('mousePressed', ...from, on)
    await mouse('mouseMoved', (from[0] + to[0]) / 2, (from[1] + to[1]) / 2, on)
    await mouse('mouseMoved', ...to, on)
    await mouse('mouseReleased', ...to, on)
  }
  const area = () => page.eval(() => {
    const { x, y, width, height } = document.querySelector('#picture')!.getBoundingClientRect()
    return { x, y, width, height }
  })

  /** Finds the red square on the screen, as a user does, in the pixels of the page. */
  async function findTarget(on: Page) {
    const { data } = await on.send('Page.captureScreenshot')
    return on.eval(async (data) => {
      const bitmap = await createImageBitmap(new Blob([
        Uint8Array.from(atob(data), char => char.charCodeAt(0)),
      ]))
      const context = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')!
      context.drawImage(bitmap, 0, 0)
      const pixels = context.getImageData(0, 0, bitmap.width, bitmap.height).data
      let [left, top, right, bottom] = [Infinity, Infinity, 0, 0]
      for (let i = 0; i < pixels.length; i += 4) {
        // Red under the shade around the box
        if (Math.abs(pixels[i]! - 132) > 8 || Math.abs(pixels[i + 1]! - 8) > 8 || Math.abs(pixels[i + 2]! - 15) > 8)
          continue
        const x = i / 4 % bitmap.width
        const y = Math.floor(i / 4 / bitmap.width)
        left = Math.min(left, x)
        top = Math.min(top, y)
        right = Math.max(right, x + 1)
        bottom = Math.max(bottom, y + 1)
      }
      const scale = innerWidth / bitmap.width
      return {
        left: left * scale,
        top: top * scale,
        right: right * scale,
        bottom: bottom * scale,
      }
    }, data)
  }

  it.each([
    [1, 1],
    [1, 2],
    [1.25, 1.5],
    [0.5, 1],
    [2, 1],
    [2, 2],
  ])('is right at zoom %f and density %f', async (zoom, density) => {
    const own = await browser.page(`${inLook('import.html')}&screen=box-marked`)
    await own.send('Emulation.setDeviceMetricsOverride', {
      width: 1200,
      height: 900,
      deviceScaleFactor: density,
      mobile: false,
    })
    await own.eval(zoom => (globalThis as any).chrome.tabs.setZoom(zoom), zoom)
    await settle(own)
    expect(await own.eval(() => devicePixelRatio)).toBeCloseTo(zoom * density)
    const { left, top, right, bottom } = await findTarget(own)
    expect(right - left).toBeGreaterThan(50)
    // Backwards, which must make no difference
    await drag([right, bottom], [left, top], own)
    await own.key('Enter')
    const box = await lastBox(own)
    const target = await own.eval(() => (globalThis as any).target as Box)
    for (const key of ['x', 'y', 'width', 'height'] as const)
      expect(Math.abs(box[key] - target[key]), `${key} of ${JSON.stringify(box)}`).toBeLessThanOrEqual(6)
    await own.eval(() => (globalThis as any).chrome.tabs.setZoom(1))
    await own.close()
  })

  it('ends at the edge of the picture when the mouse goes beyond it', async () => {
    await show('box')
    const { x, y, width, height } = await area()
    await drag([x + width / 2, y + height / 2], [x - 30, y - 30])
    await page.key('Enter')
    expect(await lastBox()).toEqual({
      x: 0,
      y: 0,
      width: expect.closeTo(640, -1),
      height: expect.closeTo(360, -1),
    })
  })

  it('stays as it was after a click, and is never too small for a code', async () => {
    await show('box')
    await page.key('Enter')
    const before = await lastBox()
    const { x, y, width } = await area()
    await drag([x + 20, y + 20], [x + 21, y + 21])
    await page.key('Enter')
    expect(await lastBox()).toEqual(before)
    await drag([x + 20, y + 20], [x + width / 2, y + 21])
    await page.key('Enter')
    expect(await lastBox()).toMatchObject({ height: 32 })
    expect((await lastBox()).width).toBeGreaterThan(500)
  })

  it('can be drawn with a finger, and comes back if Chrome takes the finger away', async () => {
    await show('box')
    await page.key('Enter')
    const before = await lastBox()
    const { x, y, width, height } = await area()
    const touch = (type: string, ...touchPoints: { x: number, y: number }[]) => page.send('Input.dispatchTouchEvent', { type, touchPoints })
    const [from, to] = [
      { x: x + width / 4, y: y + height / 4 },
      { x: x + width / 2, y: y + height / 2 },
    ]
    await touch('touchStart', from)
    await touch('touchMove', to)
    await touch('touchCancel')
    await page.key('Enter')
    expect(await lastBox()).toEqual(before)
    await touch('touchStart', from)
    await touch('touchMove', to)
    await touch('touchEnd')
    await page.key('Enter')
    const box = await lastBox()
    expect(box).not.toEqual(before)
    expect(box.x + box.width).toBeCloseTo(640, -1)
    expect(box.y + box.height).toBeCloseTo(360, -1)
  })

  it('works by keyboard alone', async () => {
    await show('box')
    expect(await focused(page)).toBe('picture')
    await page.key('Enter')
    expect(await lastBox()).toEqual({
      x: 520,
      y: 240,
      width: 240,
      height: 240,
    })
    await page.key('ArrowLeft', { repeats: 1 })
    await page.key('ArrowDown')
    await page.key('ArrowRight', { shift: true })
    await page.key('ArrowUp', { shift: true, repeats: 1 })
    await page.key('Enter')
    expect(await lastBox()).toEqual({
      x: 494,
      y: 253,
      width: 253,
      height: 214,
    })
    await expect.poll(spoken).toContain('39% from the left, 35% from the top, 20% wide, 30% high')
    await page.key('ArrowLeft', { repeats: 60 })
    await page.key('ArrowRight', { shift: true, repeats: 150 })
    await page.key('Enter')
    expect(await lastBox()).toMatchObject({ x: 0, width: 1280 })
    // The page did not scroll meanwhile.
    expect(await page.eval(() => scrollY)).toBe(0)
    await page.key('Tab')
    expect(await focused(page)).toBe('Read this part')
    await page.key('Tab')
    await page.key('Enter')
    expect((await events()).at(-1)).toEqual(['cancel', null])
  })

  it('takes no other box while one is read, and says if it had no code', async () => {
    await show('box')
    await give({ reading: true })
    await page.key('Enter')
    await page.key('ArrowLeft')
    expect(await events()).toEqual([])
    await give({ reading: false, problem: 'nothing' })
    await expect.poll(spoken).toContain('Draw the box around the whole code')
    await page.key('Enter')
    expect(await lastBox()).toMatchObject({ x: 520 })
  })

  it('waits for its picture, and says if it is gone', async () => {
    await show('box-waiting')
    expect(await page.eval(() => document.querySelectorAll('[role=progressbar]').length)).toBe(1)
    await page.eval(() => {
      const { give, website } = globalThis as any
      give({
        picture: website(false, 500, 900),
      })
    })
    await expect.poll(() => focused(page)).toBe('picture')
    const { width, height } = await area()
    expect(width / height).toBeCloseTo(5 / 9, 1)
    await page.key('Enter')
    expect(await lastBox()).toEqual({
      x: 167,
      y: 367,
      width: 167,
      height: 167,
    })
    await give({ picture: null, gone: true })
    await expect.poll(() => text()).toContain('scan it again')
  })
})

describe('the camera', () => {
  it.each([
    ['off', 'Start camera', 'start'],
    ['asking', 'Cancel', 'stop'],
    ['refused', 'Try again', 'start'],
    ['none', 'Try again', 'start'],
    ['inUse', 'Try again', 'start'],
    ['stopped', 'Start camera', 'start'],
    ['on', 'Stop camera', 'stop'],
  ])('has a way on while it is %s', async (state, button, event) => {
    await show(`camera-${state}`)
    expect(await page.eval(() => document.querySelectorAll('video').length)).toBe(state === 'on'
      ? 1
      : 0)
    await press(button)
    expect(await events()).toEqual([
      [event, null],
    ])
  })

  it.each([
    ['off', 'Use the camera', 'cameraStart'],
    ['asking', 'Cancel', 'cameraStop'],
    ['refused', 'Try again', 'cameraStart'],
    ['on', 'Stop camera', 'cameraStop'],
    ['popup', 'Use the camera on the full page', 'cameraStart'],
  ])('is in the dialog of a form: %s', async (state, button, event) => {
    await show(`form-${state}`)
    await press(button)
    expect(await events()).toEqual([
      [event, null],
    ])
  })

  it('is not offered in the popup for a saved entry', async () => {
    await show('form-popup-saved')
    expect(await page.eval(() => document.body.textContent)).not.toContain('Use the camera')
  })

  it('has a text of its own for every state', async () => {
    const all = []
    for (const state of [
      'off',
      'asking',
      'refused',
      'none',
      'inUse',
      'stopped',
      'on',
    ]) {
      await show(`camera-${state}`)
      all.push(await text())
    }
    expect(new Set(all).size).toBe(7)
  })

  it('shows the picture of the camera, and keeps the focus on the page when it stops', async () => {
    await show('camera-on')
    await expect.poll(() => page.eval(() => document.querySelector('video')!.videoWidth)).toBe(640)
    await press('Stop camera')
    await give({ state: 'stopped', stream: null })
    await expect.poll(() => focused(page)).toBe('Google Authenticator')
    expect(await text()).toContain('Camera stopped')
  })

  it('counts the codes of an export and names one that is from another', async () => {
    await show('camera-parts')
    expect(await text('h1')).toBe('2 of 3 scanned')
    expect(await text()).toContain('Show the last QR code')
    await give({
      parts: {
        scanned: [1, 2, 3],
        count: 3,
      },
    })
    await expect.poll(spoken).toContain('3 of 3 scanned')
    await give({ problem: 'otherExport' })
    await expect.poll(spoken).toContain('This code is from another export')
    await press('Start again')
    expect(await events()).toEqual([
      ['restart', null],
    ])
  })

  it('leaves the focus where it is when another part is scanned', async () => {
    const scanned = async (numbers: number[]) => {
      await give({
        parts: { scanned: numbers, count: 4 },
      })
      await expect.poll(() => text('h1')).toBe(`${numbers.length} of 4 scanned`)
      await settle(page)
    }
    await show('camera-parts')
    await page.eval(() => [
      ...document.querySelectorAll('button'),
    ].find(({ textContent }) => textContent.trim() === 'Stop camera')!.focus())
    await scanned([1, 2, 3])
    expect(await focused(page)).toBe('Stop camera')

    // The first link makes the title a number.
    await show('camera-off')
    await press('Paste a link')
    await page.click('#link')
    await scanned([1])
    expect(await focused(page)).toBe('link')
    await scanned([1, 2])
    expect(await focused(page)).toBe('link')
  })

  it('goes to the title when the button to start again is gone', async () => {
    await show('camera-parts-off')
    await press('Start again')
    await give({ parts: null, problem: null })
    await expect.poll(() => focused(page)).toBe('Google Authenticator')
  })

  it('draws no millions of steps for a hostile code', async () => {
    await show('camera-parts')
    await give({
      parts: {
        scanned: [1],
        count: 2_147_483_647,
      },
    })
    await expect.poll(() => text('h1')).toBe('1 of 2147483647 scanned')
    expect(await page.eval(() => document.querySelectorAll('[role=progressbar] *').length)).toBeLessThan(5)
  })

  it('gives advice after 5 seconds in which nothing was read', async () => {
    const advice = () => page.eval(() => !!document.querySelector('#advice'))
    await show('camera-parts')
    const wait = (ms: number) => page.eval(ms => new Promise<void>(resolve => setTimeout(resolve, ms)), ms)
    await wait(3000)
    await give({
      parts: {
        scanned: [1, 2, 3],
        count: 4,
      },
    })
    await wait(3000)
    expect(await advice()).toBe(false)
    await expect.poll(advice).toBe(true)
    expect(await text('#advice')).toContain('at most 3 accounts at a time. Hold the phone straight, 15 to 25 cm away.')
  })

  it('takes a picture that is pasted, and a link', async () => {
    await show('camera-codes')
    await page.eval(() => {
      const clipboardData = new DataTransfer()
      clipboardData.items.add(new File(['x'], 'code.png', { type: 'image/png' }))
      document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true }))
    })
    await press('Paste a link')
    await page.click('#link')
    await page.type('otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP')
    await press('Read the link')
    expect(await events()).toEqual([
      ['picture', 'code.png'],
      ['link', 'otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP'],
    ])
  })

  it('asks for no link when it scans a kit', async () => {
    await show('camera-kit')
    expect(await text()).not.toContain('link')
  })
})

describe('the list before an import', () => {
  const list = () => page.eval(() => [
    ...document.querySelectorAll('#offered li'),
  ].map(row => [
    row.querySelector('[role=checkbox]')!.getAttribute('aria-checked') === 'true',
    row.textContent.replaceAll(/[\u2068\u2069]/g, '').trim(),
  ]))

  it('has every kind of entry, chosen as the design says', async () => {
    await show('review-all')
    expect(await list()).toEqual([
      [true, 'GitHubalex@example.com · https://github.com, https://gist.github.com · New'],
      [true, 'Cloudflarealex@example.com · New · Without the website cloudflare login: y3p takes only https'],
      [false, 'Googlealex@example.com · Already there, with other details: notes'],
      [false, 'Forumalex@example.com · Already there as “Old forum”, in the trashRestore'],
      [true, 'Bankalex@example.com · Same name, different key'],
      [false, 'GitHubalex@example.com · Twice in this import'],
    ])
    const refused = await text('#refused')
    expect(refused).toContain('2 entries can’t be imported')
    expect(refused).toContain('Metro Pass · Counter-based code (HOTP)')
    expect(refused).toContain('Entry 8 · Setup key missing or unreadable.')
    expect(refused).toContain('its JSON download can')
  })

  it('gives only what is chosen, by keyboard alone', async () => {
    await show('review-all')
    await page.key('Tab')
    await page.key(' ')
    await page.key('Tab')
    await page.key('Tab')
    await page.key(' ')
    expect(await text('#import')).toBe('Import 3 codes')
    await page.key('Tab')
    await page.key('Tab')
    expect(await focused(page)).toBe('Restore Forum from the trash')
    await page.key('Enter')
    await page.eval(() => document.querySelector<HTMLElement>('#import')!.focus())
    await page.key('Enter')
    expect(await events()).toEqual([
      ['restore', 3],
      [
        'import',
        [1, 2, 4],
      ],
    ])
  })

  it('says that an entry is out of the trash, and keeps the focus on its row', async () => {
    await show('review-all')
    await page.eval(() => document.querySelector<HTMLElement>('[aria-label^=Restore]')!.focus())
    await page.key('Enter')
    await page.eval(() => {
      const { give, rows } = globalThis as any
      give({
        rows: rows.map((row: object) => ({ ...row, inTrash: false })),
      })
    })
    await expect.poll(spoken).toContain('Forum restored')
    expect(await page.eval(() => document.activeElement!.matches('#offered li:nth-child(4) [role=checkbox]'))).toBe(true)
  })

  it('imports nothing if nothing is chosen, and only once', async () => {
    await show('review')
    await page.click('#offered li:nth-child(1) [role=checkbox]')
    await page.click('#offered li:nth-child(2) [role=checkbox]')
    expect(await text('#import')).toBe('Nothing chosen')
    await page.click('#import')
    await page.click('#offered li:nth-child(2) [role=checkbox]')
    expect(await text('#import')).toBe('Import 1 code')
    await give({ saving: true })
    await page.click('#import')
    expect(await events()).toEqual([])
  })

  it('names the parts that are missing', async () => {
    await show('review-parts')
    expect(await text()).toContain('Part 2 of 3 is missing')
    await page.click('#offered li:nth-child(1) [role=checkbox]')
    await press('Scan what is missing')
    // With what the user chose, for the list that comes after it
    expect(await events()).toEqual([
      [
        'scan',
        [1],
      ],
    ])
    await show('review')
    expect(await text()).not.toContain('is missing')
  })

  it('tries another password for what did not open, and keeps what the user chose', async () => {
    await show('review-locked')
    expect(await text()).toContain('3 entries did not open')
    await page.click('#offered [role=checkbox]')
    await page.click('#other-password')
    await page.type(' Café ')
    await page.key('Enter')
    expect(await events()).toEqual([
      ['password', ' Café '],
    ])
    await give({ trying: true })
    await page.key('Enter')
    await give({ trying: false, wrong: true })
    await expect.poll(spoken).toContain('It opened no more entries.')
    expect(await events()).toHaveLength(1)

    const open = (opened: number) => page.eval((opened) => {
      const { give, withPasswords } = globalThis as any
      give({
        rows: withPasswords(opened),
        locked: 3 - opened,
        wrong: false,
      })
    }, opened)
    await open(2)
    await expect.poll(spoken).toContain('2 more entries opened')
    expect((await list()).map(([chosen]) => chosen)).toEqual([false, true, true])
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('#other-password')!.value)).toBe('')
    await open(3)
    await expect.poll(() => focused(page)).toBe('Review 4 entries for Personal')
    expect(await page.eval(() => !!document.querySelector('#other-password'))).toBe(false)
  })

  it('has room for 1,000 entries', async () => {
    const own = await browser.page(inLook('import.html'))
    const took = await own.eval(async () => {
      const start = performance.now()
      ;(globalThis as any).show('review-many')
      await new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve)))
      return performance.now() - start
    })
    // Much more than it takes, because the computer may be busy or slow, as those of GitHub.
    expect(took).toBeLessThan(20_000)
    const change = await own.eval(async () => {
      const boxes = document.querySelectorAll<HTMLElement>('#offered [role=checkbox]')
      const start = performance.now()
      boxes[999]!.click()
      await new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve)))
      const { top, bottom } = document.querySelector('#import')!.getBoundingClientRect()
      return {
        count: boxes.length,
        took: performance.now() - start,
        text: document.querySelector('#import')!.textContent.trim(),
        isVisible: top >= 0 && bottom <= innerHeight,
      }
    })
    expect(change.took).toBeLessThan(4000)
    expect(change).toMatchObject({ count: 1000, text: 'Import 999 codes', isVisible: true })
    await own.close()
  })

  it.each([
    [1200, 800, 16, false],
    [1200, 800, 16, true],
    [800, 600, 16, true],
    [1200, 800, 32, true],
    [360, 640, 32, false],
    [360, 640, 32, true],
    [320, 256, 16, true],
  ])('hides nothing that has the focus behind the bar at the bottom: %i x %i, text of %i px, after a failed save: %s', async (width, height, size, failed) => {
    const own = await browser.page(inLook('import.html'))
    await own.send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await own.eval((size) => {
      document.documentElement.style.fontSize = `${size}px`
    }, size)
    await show('review-many', own)
    if (failed) {
      await own.eval(() => (globalThis as any).give({
        problem: { text: 'There is no space left on this device.' },
      }))
      await settle(own)
      // Why it failed is on the screen, although the list is long.
      expect(await own.eval(() => {
        const title = [
          ...document.querySelectorAll('main p'),
        ].find(({ textContent }) => textContent.trim() === 'Nothing was imported')!
        const { top, bottom } = title.getBoundingClientRect()
        return top >= 0 && bottom <= innerHeight
      })).toBe(true)
      await own.eval(() => document.querySelector<HTMLElement>('h1')!.focus())
    }
    for (let i = 0; i < 20; i++) {
      await own.key('Tab')
      expect(await own.eval(() => {
        const { x, y, width, height } = document.activeElement!.getBoundingClientRect()
        return document.activeElement!.contains(document.elementFromPoint(x + width / 2, y + height / 2))
      }), `Tab ${i + 1}`).toBe(true)
    }
    await own.close()
  })

  it('shows foreign names as they are', async () => {
    await show('review-hostile')
    expect(await page.eval(() => document.querySelectorAll('main img').length)).toBe(0)
    expect(await text()).toContain('<img src=x onerror=alert(1)>')
  })

  it('says why nothing was saved, and can try again', async () => {
    await show('review-failed')
    expect(await text()).toContain('There is no space left on this device.')
    expect(await spoken()).toContain('Nothing was imported. There is no space left on this device.')
    await press('Import 2 codes')
    expect(await events()).toEqual([
      [
        'import',
        [0, 1],
      ],
    ])
  })
})

describe('after an import', () => {
  it('asks for a backup, and speaks of deleting the old file only when there is one', async () => {
    await show('done')
    expect(await text()).not.toMatch(/delete/i)
    await press('Export a backup')
    expect(await events()).toEqual([
      ['export', null],
    ])
    await give({ backedUp: true })
    await expect.poll(() => text('#cleanup')).toMatch(/Check .* Delete them/)
    expect(await text('#backup')).toBeNull()
  })

  it('lets the user delete the old file without a condition only if it holds nothing else', async () => {
    const all = 'After that, delete the export file'
    const some = 'Delete them only when you no longer need that'
    const cleanup = async (props: object) => {
      await give({ backedUp: true, parts: null, ...props })
      await settle(page)
      return await text('#cleanup')
    }
    await show('done')
    const rows: any[] = await page.eval(() => (globalThis as any).rows)
    // Added, already there, or twice
    const complete = rows.slice(0, 6).map(row => ({ ...row, leftOut: [], differs: [] }))
    const added = [0, 1, 4]
    expect(await cleanup({ rows: complete, added })).toContain(all)
    expect(await cleanup({
      rows: complete,
      added,
      parts: {
        scanned: [1, 2],
        count: 2,
      },
    })).toContain(all)
    for (const props of [
      // Added without a website
      {
        rows: rows.slice(0, 6),
        added,
      },
      // Refused
      { rows, added },
      // Left out by the user: a new one, and one with the same name
      {
        rows: complete,
        added: [1, 4],
      },
      {
        rows: complete,
        added: [0, 1],
      },
      {
        rows: complete,
        added,
        parts: {
          scanned: [1, 3],
          count: 3,
        },
      },
    ]) {
      const said = await cleanup(props)
      expect(said).toContain(some)
      expect(said).not.toContain(all)
    }
  })

  it('speaks of passwords after a list of them', async () => {
    await show('review-passwords')
    expect(await text('#import')).toBe('Import 3 entries')
    expect(await text('#offered')).toContain('Same name, different login')
    expect(await text('#offered')).toMatch(/Old forum\s.*In the trash when it was exported/s)
    expect(await text('#refused')).toContain('Metro Pass · Without a password')
    await show('done-passwords')
    expect(await text()).toMatch(/2 entries added.*Open passwords/s)
    expect(await text('#cleanup')).toMatch(/Sign in to some websites .* The exported file may be the only copy .* read your passwords/)
    const rows = await page.eval(() => (globalThis as any).passwords)
    await give({
      rows: rows.slice(0, 2).map((row: any) => ({ ...row, leftOut: [] })),
    })
    await expect.poll(() => text('#cleanup')).toMatch(/After that, delete the exported file/)
  })

  it('names what else of a file stays behind, and does not say to delete that file at once', async () => {
    const some = /only when you no longer need|may be the only copy/
    await show('review-passwords')
    expect(await text('#unread')).toMatch(/does not import these parts of the file.*folder.*username2.*copy what you need/s)
    await show('done-passwords')
    const rows = await page.eval(() => (globalThis as any).passwords)
    await give({
      rows: rows.slice(0, 1),
      added: [0],
      unread: ['folder'],
    })
    await expect.poll(() => text('#unread')).toContain('folder')
    expect(await text('#cleanup')).toMatch(some)
    await show('done-tokens')
    expect(await text()).toMatch(/Without 2 earlier versions: a vault keeps 10/)
    expect(await text()).toMatch(/with other details: expiry date, earlier versions/)
    expect(await text('#cleanup')).toMatch(some)
    await press('Open tokens')
    expect(await events()).toContainEqual(['open', 'token'])
  })

  it('tells the password of a login from its code', async () => {
    await show('review-bitwarden')
    const offered = await text('#offered')
    expect(offered).toMatch(/Forum\s+Password and Passkey · .*Forum\s+One-time code · .*Old bank\s+Passkey · .*Archived in the other app/s)
    expect(await page.eval(() => document.querySelector('[data-index="8"] [role=checkbox]')!.ariaChecked)).toBe('false')
    await show('done-bitwarden')
    expect(await text('#left')).toMatch(/Forum\s+Password and Passkey · /)
    // Without others, nobody needs it.
    await show('review')
    expect(await text('#offered')).not.toContain('One-time code')
  })

  it('names what is lost of an entry that was there before, and does not say to delete its file at once', async () => {
    await show('done-bitwarden')
    await press('Show all 9')
    expect(await text('#left')).toMatch(/Shop\s+Password · alex@example.com · Already there · Without the website http:\/\/shop.example: .*Without 2 earlier versions: .*Some passkeys couldn’t be read/)
    expect(await text('#left')).toMatch(/Old bank\s+Passkey · alex@example.com · Archived in the other app/)
    const rows: any[] = await page.eval(() => (globalThis as any).bitwarden)
    const shop = rows[9]
    const nothing = { leftOut: [], lostVersions: 0, lacks: [] }
    const cleanup = async (change: object) => {
      await give({
        rows: [
          rows[1],
          {
            ...shop,
            ...nothing,
            ...change,
          },
        ],
        added: [1],
      })
      await settle(page)
      return await text('#cleanup')
    }
    expect(await cleanup({})).toContain('After that, delete the exported file')
    for (const already of ['same', 'repeated']) {
      for (const change of [
        {
          leftOut: ['http://shop.example'],
        },
        { lostVersions: 1 },
        {
          lacks: ['fields'],
        },
      ])
        expect(await cleanup({ already, ...change })).toContain('may be the only copy')
    }
  })

  it('names what was left out, and why', async () => {
    await show('done')
    await press('Show all 6')
    const left = await text('#left')
    for (const line of [
      'Cloudflare\nalex@example.com · Added without the website cloudflare login',
      'Google\nalex@example.com · Already there',
      'Forum\nalex@example.com · Already there as “Old forum”, in the trash',
      'GitHub\nalex@example.com · Twice in this import',
      'Metro Pass\nCounter-based code',
      'Entry 8\nSetup key missing',
    ])
      expect(left).toContain(line)
    await show('done-parts')
    expect(await text()).toContain('Part 2 of 3 is missing')
  })
})

describe('the password of a file', () => {
  it('is given on as it was typed, and says if it is wrong', async () => {
    await show('password')
    await page.click('#file-password')
    await page.type(' Ünï ')
    await page.key('Enter')
    expect(await events()).toEqual([
      ['open', ' Ünï '],
    ])
    await give({ opening: true })
    await page.key('Enter')
    await give({ opening: false, wrong: true })
    await expect.poll(spoken).toContain('The password is wrong, or the file is damaged.')
    expect(await events()).toHaveLength(1)
  })
})

it('cuts no text off on a narrow page with large text, and puts the focus on every new title', async () => {
  const own = await browser.page(inLook('import.html'))
  await own.send('Emulation.setDeviceMetricsOverride', {
    width: 360,
    height: 640,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await own.eval(() => {
    document.documentElement.style.fontSize = '32px'
  })
  const screens: string[] = await own.eval(() => (globalThis as any).screens)
  expect(screens.length).toBeGreaterThan(50)
  for (const screen of screens) {
    await show(screen, own)
    const { focus, wide, mains } = await own.eval(() => ({
      mains: document.querySelectorAll('main').length,
      focus: document.activeElement!.id || document.activeElement!.localName,
      wide: [
        ...document.querySelectorAll('main *, [role=dialog] *'),
      ]
        .filter(element => element.checkVisibility() && !element.closest('video, #picture, .sr-only') && element.getBoundingClientRect().right > innerWidth + 1)
        .map(element => element.outerHTML.slice(0, 120)),
    }))
    expect(wide, screen).toEqual([])
    // A dialog stands over a page, and has the focus on its first control.
    if (screen.startsWith('form-'))
      continue
    expect(mains, screen).toBe(1)
    expect(focus, screen).toBe(/^box(?!-waiting|-gone)/.test(screen)
      ? 'picture'
      : 'h1')
  }
  await own.close()
})

it.each(['page-nothing', 'page-kit', 'pick'])('fits into the popup, also with large text: %s', async (screen) => {
  const own = await browser.page(`${inLook('import.html')}&popup&screen=${screen}`)
  await own.send('Emulation.setDeviceMetricsOverride', {
    width: 420,
    height: 560,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await own.eval(() => {
    document.documentElement.style.fontSize = '32px'
  })
  expect(await cutOff(own)).toEqual([])
  expect(await own.eval(() => document.querySelectorAll('main').length)).toBe(1)
  await own.close()
})
