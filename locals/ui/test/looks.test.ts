import type { Browser, Page } from '@local/browser-tests'
import type { Theme } from '../src/theme'
import { launch, until } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { builtInThemes, tintedTheme, writeTheme } from '../src/theme'
import { WARNINGS } from '../src/theme/colours'
import { hex } from '../src/theme/tinted'
import { extension } from './build'
import { asDrawn, contrastOf, settle } from './helpers'

// The looks and themes themselves. All other tests run in each look: see `vitest.config.ts`.

const looks = ['calm', 'compact', 'large'] as const
const modes = ['light', 'dark'] as const
const everyTheme = looks.flatMap(look => modes.map(mode => [look, mode] as const))
const fonts = {
  calm: 'IBM Plex Sans',
  compact: 'Roboto Condensed',
  large: 'Manrope',
}

let browser: Browser
beforeAll(async () => {
  browser = await launch({ extension, chrome: 'current' })
})
afterAll(() => browser?.close())

async function open(file: string, theme: Record<string, string>): Promise<Page> {
  const page = await browser.page(`${file}?${new URLSearchParams(theme)}`)
  // It loads its language before it draws, and a slider places its thumb a frame later.
  await until(() => page.eval(() => !document.querySelector('#app:empty')), 'the page to draw')
  await page.eval(() => document.fonts.ready.then(() =>
    new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))))
  return page
}

/** Everything that is drawn in an element: where it stands in there, its font and its colours. */
function drawing(page: Page, selector: string) {
  return page.eval((selector) => {
    const root = document.querySelector(selector)!
    const { x, y } = root.getBoundingClientRect()
    const round = (value: number) => Math.round(value * 10) / 10
    return [
      root,
      ...root.querySelectorAll('*'),
    ].map((element) => {
      const box = element.getBoundingClientRect()
      const style = getComputedStyle(element)
      return {
        element: `${element.localName} ${element.textContent.trim().slice(0, 20)}`,
        // Without a box: what is not shown
        box: element.getClientRects().length > 0 && [
          box.x - x,
          box.y - y,
          box.width,
          box.height,
        ].map(round),
        style: [
          'font',
          'letterSpacing',
          'color',
          'backgroundColor',
          'backgroundImage',
          'borderColor',
          'borderWidth',
          'borderRadius',
          'boxShadow',
          'colorScheme',
          'accentColor',
          'scrollbarColor',
        ].map(name => style[name as 'font']),
        placeholder: getComputedStyle(element, '::placeholder').color,
      }
    })
  }, selector)
}

it('draws each look inside each other look as in its own', async () => {
  const pages = new Map<string, Page>()
  for (const [look, mode] of everyTheme)
    pages.set(`${look}-${mode}`, await open('looks.html', { look, mode }))
  const seen = new Set<string>()
  for (const [name, own] of pages) {
    const expected = await drawing(own, `#${name}`)
    expect(expected.length).toBeGreaterThan(80)
    seen.add(JSON.stringify(expected))
    for (const [around, page] of pages)
      expect(await drawing(page, `#${name}`), `${name} in ${around}`).toEqual(expected)
  }
  // The control: they do differ.
  expect(seen.size).toBe(6)
})

it.each(looks)('places the rows of %s as in the drawings', async (look) => {
  const page = await open('looks.html', { look: 'calm', mode: 'light' })
  const { row, next, name, account, code, button } = await page.eval((preview) => {
    const [first, second] = document.querySelectorAll(`${preview} li`)
    const box = (element: Element) => {
      const { x, y, width, height, right, bottom } = element.getBoundingClientRect()
      return { x, y, width, height, right, bottom }
    }
    const [name, account, code] = ['b', 'b + span', '.text-code'].map(part => box(first!.querySelector(part)!))
    return {
      row: box(first!),
      next: box(second!),
      name: name!,
      account: account!,
      code: code!,
      button: box(document.querySelector(`${preview} input`)!),
    }
  }, `#${look}-light`)
  expect([row.height, next.y - row.y, button.height]).toEqual({
    calm: [60, 64, 40],
    compact: [30, 30, 28],
    large: [80, 88, 48],
  }[look])
  expect(account.y > name.y + 10, 'the account is below the name').toBe(look === 'calm')
  expect(code.y > account.bottom - 5, 'the code is below both').toBe(look === 'large')
  expect(code.x > account.right, 'the code is beside both').toBe(look !== 'large')
})

describe('the font', () => {
  /** The fonts that Chrome really took. */
  async function drawnWith(page: Page, selector: string): Promise<string[]> {
    await page.send('DOM.enable')
    await page.send('CSS.enable')
    const { root } = await page.send('DOM.getDocument')
    const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector })
    const { fonts } = await page.send('CSS.getPlatformFontsForNode', { nodeId })
    return fonts.map((font: any) => font.familyName)
  }

  it.each(looks)('of %s alone is loaded, and draws the text', async (look) => {
    const page = await open('popup.html', { look })
    const loaded = () => page.eval(() => document.fonts.ready.then(() =>
      [...document.fonts].filter(({ status }) => status !== 'unloaded').map(({ family }) => family.replaceAll('"', ''))))
    expect(await loaded()).toEqual([fonts[look]])
    expect(await drawnWith(page, '#list b')).toEqual([
      expect.stringContaining(fonts[look]),
    ])

    // Other letters have files of their own, and what none has comes from the system.
    const write = async (text: string) => {
      await page.eval((text) => {
        document.querySelector('h1')!.className = ''
        document.querySelector('h1')!.textContent = text
      }, text)
      await settle(page)
    }
    const ours = [
      expect.stringContaining(fonts[look]),
    ]
    for (const [index, text] of ['Łódź', 'ằ', 'Ж', 'Ω'].entries()) {
      await write(text)
      await expect.poll(loaded).toHaveLength(index + 2)
      expect(await drawnWith(page, 'h1'), text).toEqual(ours)
    }
    await write('鍵')
    expect(await loaded()).toHaveLength(5)
    expect(await drawnWith(page, 'h1')).not.toEqual(ours)
  })

  it.each(looks)('lets nothing move when the codes of %s change', async (look) => {
    const page = await open('looks.html', { look })
    const places = (code: string) => page.eval((selector, code) => {
      const row = document.querySelector(selector)!
      row.querySelector('.text-code')!.textContent = code
      return Array.from(row.querySelectorAll('b, b + span, .text-code, button'), element => element.getBoundingClientRect().x)
    }, `#${look}-light li`, code)
    const before = await places('000 000')
    for (const code of ['111 111', '909 090', '747 174'])
      expect(await places(code), code).toEqual(before)
    // The control: beside the name, a code of another width does stand elsewhere. In Large it has its own
    // line, as the 9 of that font is wider than the other digits.
    const moves = JSON.stringify(await places('0')) !== JSON.stringify(before)
    expect(moves).toBe(look !== 'large')
  })
})

describe('the contrast as drawn', () => {
  /** Every text and icon with what is behind it, and every edge that shows where a control is. */
  async function faint(page: Page): Promise<string[]> {
    // A filter changes both colours after everything that is read here.
    expect(await page.eval(() => [
      ...document.querySelectorAll('body *'),
    ]
      .filter(element => getComputedStyle(element).filter !== 'none')
      .map(element => element.outerHTML.slice(0, 60)))).toEqual([])
    const found = await page.eval(() => {
      const isSeen = (colour: string) => !/^rgba\(.*, 0\)$|\/ 0\)$/.test(colour)
      const ground = (element: Element | null): string => {
        const { backgroundColor } = getComputedStyle(element ?? document.body)
        return !element || isSeen(backgroundColor)
          ? backgroundColor
          : ground(element.parentElement)
      }
      const pairs: { what: string, colours: [string, string], least: number }[] = []
      for (const element of document.querySelectorAll('body *')) {
        if (!element.checkVisibility() || element.closest('.sr-only, [disabled], script'))
          continue
        const { color, borderTopColor, borderTopWidth } = getComputedStyle(element)
        const what = `${element.localName}#${element.id} ${element.textContent.trim().slice(0, 30)}`
        const isField = element.matches('input, textarea, [role=combobox]')
        if (isField || Array.from(element.childNodes).some(node => node.nodeType === Node.TEXT_NODE && node.textContent!.trim())) {
          pairs.push({
            what,
            colours: [
              color,
              ground(element),
            ],
            least: 4.5,
          })
        }
        if (isField) {
          pairs.push({
            what: `placeholder of ${what}`,
            colours: [
              getComputedStyle(element, '::placeholder').color,
              ground(element),
            ],
            least: 4.5,
          })
        }
        if (element.localName === 'svg') {
          pairs.push({
            what: `icon in ${element.parentElement!.outerHTML.slice(0, 60)}`,
            colours: [
              color,
              ground(element),
            ],
            least: 3,
          })
        }
        const isControl = isField || element.matches('button, [role=switch], [role=checkbox], [role=radio], [role=slider], [role=progressbar] > span, span:has(> [role=slider])')
        if (isControl && borderTopWidth !== '0px' && isSeen(borderTopColor)) {
          pairs.push({
            what: `edge of ${what}`,
            colours: [
              borderTopColor,
              ground(element.parentElement),
            ],
            least: 3,
          })
          if (isField || element.matches('[role=switch][data-state=unchecked]')) {
            pairs.push({
              what: `edge in ${what}`,
              colours: [
                borderTopColor,
                ground(element),
              ],
              least: 3,
            })
          }
        }
        // The row that Enter copies, against its own ground and the one beside it
        if (element.matches('[data-current] > :first-child')) {
          const { outlineStyle, outlineColor } = getComputedStyle(element)
          for (const beside of [element, element.parentElement]) {
            pairs.push({
              what: `edge of the current row, ${outlineStyle}`,
              colours: [
                outlineStyle === 'none'
                  ? ground(beside)
                  : outlineColor,
                ground(beside),
              ],
              least: 3,
            })
          }
        }
        // The knob of a switch shows its state.
        if (element.parentElement?.matches('[role=switch]')) {
          pairs.push({
            what: `knob in ${element.parentElement.id}`,
            colours: [
              ground(element),
              ground(element.parentElement),
            ],
            least: 3,
          })
        }
      }
      return pairs
    })
    expect(found.length).toBeGreaterThan(30)
    const contrasts = await contrastOf(page, found.map(({ colours }) => colours))
    return found.flatMap(({ what, least }, i) => contrasts[i]! < least
      ? [`${what}: ${contrasts[i]!.toFixed(2)}`]
      : [])
  }

  async function check(theme: Record<string, string>) {
    const page = await open('index.html', theme)
    await page.eval(() => {
      const key = document.querySelector<HTMLInputElement>('#key')!
      key.focus()
      key.value = ''
      key.dispatchEvent(new Event('input'))
      key.blur()
    })
    await expect.poll(() => page.eval(() => !!document.querySelector('#key-error'))).toBe(true)
    expect(await faint(page)).toEqual([])
    for (const button of ['#main', '#loading']) {
      await page.hover(button)
      await expect.poll(() => page.eval(button => document.querySelector(button)!.matches(':hover'), button)).toBe(true)
      expect(await faint(page), `with the mouse on ${button}`).toEqual([])
    }
    await page.close()

    const popup = await open('popup.html', theme)
    expect(await faint(popup)).toEqual([])
    await popup.close()

    const list = await open('daily.html', { ...theme, state: 'list' })
    expect(await list.eval(() => document.querySelectorAll('[data-current]').length)).toBe(1)
    expect(await faint(list)).toEqual([])
    await list.close()
  }

  it.each(everyTheme)('is enough in %s, %s', (look, mode) => check({ look, mode }))

  it.each(modes)('is enough with every colour of the controls, %s', async (mode) => {
    for (const ground of [0, 60, 120, 180, 240, 300]) {
      const look = looks[ground / 60 % 3]!
      const theme = tintedTheme(look, { ground, accent: (ground + 150) % 360 }, 1.5)
      await check({
        theme: writeTheme(theme),
        mode,
      })
    }
  })

  it('is enough in a theme that is hardly allowed', async () => {
    // The lines are as dark as the edges, and no colour but the text is far from its limit.
    const light = {
      background: '#ffffff',
      surface: '#ffffff',
      text: '#767676',
      quiet: '#767676',
      line: '#767676',
      accent: '#ffffff',
      onAccent: '#767676',
    }
    await check({
      theme: writeTheme({ ...builtInThemes.calm, light }),
      mode: 'light',
    })
  })
})

describe('the colours', () => {
  /** The ground of the page, and what Chrome draws itself, such as the cross in the search field. */
  const colours = (page: Page) => page.eval(() => {
    const probe = document.createElement('i')
    probe.className = 'probe'
    document.body.append(probe)
    const sheet = new CSSStyleSheet()
    sheet.replaceSync('.probe { color: Canvas }')
    document.adoptedStyleSheets.push(sheet)
    return [getComputedStyle(document.body).backgroundColor, getComputedStyle(probe).color]
  })
  const backgrounds = {
    calm: { light: 'rgb(251, 241, 234)', dark: 'rgb(23, 35, 58)' },
    compact: { light: 'rgb(255, 255, 255)', dark: 'rgb(28, 28, 36)' },
    large: { light: 'rgb(226, 243, 236)', dark: 'rgb(12, 59, 58)' },
  }
  const canvas = { light: 'rgb(255, 255, 255)', dark: 'rgb(18, 18, 18)' }

  it.each(everyTheme)('of %s, %s, are each in their place', async (look, mode) => {
    const page = await open('looks.html', { look: 'calm', mode: 'light' })
    const drawn = await page.eval((selector) => {
      const preview = document.querySelector(selector)!
      const of = (part: string) => getComputedStyle(preview.querySelector(part)!)
      const tab = [
        ...preview.querySelectorAll('[role=tab]'),
      ].at(-1)!
      return {
        background: getComputedStyle(preview).backgroundColor,
        surface: of('input').backgroundColor,
        text: getComputedStyle(preview).color,
        quiet: getComputedStyle(tab).color,
        line: getComputedStyle(tab.parentElement!).borderTopColor,
        accent: of('ul + div button').backgroundColor,
        onAccent: of('ul + div button').color,
        edge: of('input').borderTopColor,
        warning: of('input[aria-invalid=true]').borderTopColor,
      }
    }, `#${look}-${mode}`)
    const colours = await asDrawn(page, Object.values(drawn))
    const { quiet } = builtInThemes[look][mode]
    expect(Object.fromEntries(Object.keys(drawn).map((name, i) => [name, colours[i]]))).toEqual({
      ...builtInThemes[look][mode],
      edge: quiet,
      warning: WARNINGS[look][mode],
    })
  })

  it.each(everyTheme)('of %s follow the system, or not: %s', async (look, scheme) => {
    for (const mode of ['system', ...modes] as const) {
      const page = await open('popup.html', { look, mode })
      await page.send('Emulation.setEmulatedMedia', {
        features: [
          { name: 'prefers-color-scheme', value: scheme },
        ],
      })
      const drawn = mode === 'system'
        ? scheme
        : mode
      expect(await colours(page), mode).toEqual([backgrounds[look][drawn], canvas[drawn]])
    }
  })

  it('of the controls are those that Chrome makes of the same numbers', async () => {
    const page = await open('looks.html', {})
    // Only colours that a screen can show: of others, Chrome cuts the parts off, and changes the lightness.
    const numbers = [260, 85, 140, 30, 20, 330].flatMap((hue): [number, number, number][] => [
      [0.45, 0.02, hue],
      [0.84, 0.02, hue],
      [0.8, 0.07, hue],
      [0.25, 0.02, hue],
    ])
    const drawn = await asDrawn(page, numbers.map(([lightness, chroma, hue]) => `oklch(${lightness} ${chroma} ${hue})`))
    const mine = numbers.map(parts => hex(...parts))
    const parts = (colours: string[]) => colours.flatMap(colour => [1, 3, 5].map(at => Number.parseInt(colour.slice(at, at + 2), 16)))
    const expected = parts(drawn)
    // Chrome rounds a little differently.
    expect(Math.max(...parts(mine).map((part, i) => Math.abs(part - expected[i]!))), `${mine}, not ${drawn}`).toBeLessThanOrEqual(1)
  })

  it('change with the controls, and come back', async () => {
    const page = await open('looks.html', { look: 'calm', mode: 'light' })
    const ground = () => page.eval(() => getComputedStyle(document.body).backgroundColor)
    const before = await ground()
    await page.eval(() => document.getElementById('ground')!.focus())
    await page.key('Home')
    await expect.poll(ground).not.toBe(before)
    await page.click('#original')
    await expect.poll(ground).toBe(before)
  })
})

it('has the corners and rows of a theme, until another one has none', async () => {
  const theme: Theme = { ...builtInThemes.calm, corners: 3, rowSpacing: 1.5 }
  const page = await open('looks.html', {
    theme: writeTheme(theme),
    mode: 'light',
  })
  const sizes = (selector: string) => page.eval((selector) => {
    const root = document.querySelector(selector)!
    return [
      getComputedStyle(root.querySelector('input')!).borderRadius,
      root.querySelector('li')!.getBoundingClientRect().height,
      getComputedStyle(root.querySelector('li')!).marginBottom,
    ]
  }, selector)
  expect(await sizes('#calm-light')).toEqual(['3px', 90, '6px'])
  // Not those of the page around them
  expect(await sizes('#large-light')).toEqual(['10px', 80, '8px'])

  const corners = () => page.eval(() => getComputedStyle(document.querySelector('#original')!).borderRadius)
  expect(await corners()).toBe('3px')
  await page.eval(() => document.getElementById('look')!.focus())
  await page.key('Enter')
  await settle(page)
  await page.key('ArrowDown')
  await settle(page)
  await page.key('Enter')
  await expect.poll(corners).toBe('4px')
})
