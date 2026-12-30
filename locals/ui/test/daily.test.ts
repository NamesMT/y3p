import type { Browser, Page } from '@local/browser-tests'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest'
import { states } from '../dev/daily-data'
import { inLook, isOpen, settle, start } from './helpers'

/* eslint-disable unicorn/prefer-dom-node-text-content -- it has no space between two blocks */

// The popup of every day, on the page `dev/daily.html`: the list, the lock screen and what stands around them.

let browser: Browser
beforeAll(async () => {
  browser = await start()
})
afterAll(() => browser?.close())

const at = (state: string) => `${inLook('daily.html')}&state=${state}`
/** The form for a scanned code is loaded a moment later than the rest. */
async function drawn(page: Page): Promise<Page> {
  await expect.poll(() => text(page)).not.toBe('')
  return page
}
async function open(state: string, from = browser): Promise<Page> {
  return await drawn(await from.page(at(state)))
}
/** In the real popup, where Escape closes it */
async function openPopup(state: string): Promise<Page> {
  const page = await open(state)
  await page.eval(popup => (globalThis as any).chrome.action.setPopup({ popup }), at(state))
  await page.close()
  await browser.click(await browser.page('about:blank'))
  return await drawn(await browser.popup('daily.html'))
}

const events = (page: Page): Promise<string[]> => page.eval(() => (globalThis as any).events)
function text(page: Page, selector = 'main') {
  return page.eval(selector =>
    [
      ...document.querySelectorAll<HTMLElement>(selector),
    ].map(element => element.innerText.replaceAll(/\s+/g, ' ').trim()).join(' | '), selector)
}
const spoken = (page: Page) => text(page, '[aria-live] p')
const query = (page: Page) => page.eval(() => document.querySelector<HTMLInputElement>('[type=search]')!.value)
/** The name of the element that has the focus */
function focused(page: Page) {
  return page.eval(() => {
    const { ariaLabel, textContent } = document.activeElement!
    return ariaLabel ?? textContent.trim()
  })
}
/** What a screen reader hears of the current row, from the search field */
function current(page: Page) {
  return page.eval(() => {
    const id = document.querySelector('[type=search]')!.getAttribute('aria-activedescendant')
    return id && document.getElementById(id)!.querySelector('button')!.ariaLabel
  })
}
/** Whether the list is not scrolled away from it */
function inSight(page: Page, selector: string) {
  return page.eval((selector) => {
    const element = document.querySelector(selector)!.getBoundingClientRect()
    const list = document.querySelector('[role=grid]')!.parentElement!.getBoundingClientRect()
    return element.top >= list.top - 1 && element.bottom <= list.bottom + 1
  }, selector)
}
/** Changes something in the app around the screens. */
function set(page: Page, name: 'entries' | 'query' | 'problems', value: unknown) {
  return page.eval((name, value) => {
    (globalThis as any).app[name].value = value
  }, name, value)
}
/** The element that can be clicked and has this text or name */
async function press(page: Page, name: string): Promise<void> {
  await page.eval((name) => {
    document.querySelector('[data-press]')?.removeAttribute('data-press')
    const found = [
      ...document.querySelectorAll<HTMLElement>('button, [role^=menuitem], [role=option], [role=tab]'),
    ].find(element => element.ariaLabel === name || element.innerText.replaceAll(/\s+/g, ' ').trim() === name)
    if (!found)
      throw new Error(`No ${name}`)
    found.dataset.press = ''
  }, name)
  await page.click('[data-press]')
}
/** Every name and text that Chrome gives to a screen reader */
async function heard(page: Page): Promise<string> {
  const { nodes } = await page.send('Accessibility.getFullAXTree')
  return nodes.filter((node: any) => !node.ignored).flatMap((node: any) => [
    node.name?.value,
    node.description?.value,
    node.value?.value,
  ]).filter(Boolean).join('\n')
}

const GITHUB = 'Copy code for GitHub, alex@example.com'
const SEARCH = 'Search codes'

describe('the keyboard in the popup', () => {
  it('copies nothing with Enter when neither the search nor the website chooses a row', async () => {
    const page = await openPopup('plain')
    await expect.poll(() => focused(page)).toMatch(SEARCH)
    expect(await current(page)).toBe(null)
    await page.key('Enter')
    await settle(page)
    expect(await events(page)).toEqual([])
  })

  it('copies the entry of the website with Enter, once while it is held', async () => {
    const page = await openPopup('list')
    expect(await current(page)).toBe(GITHUB)
    await page.key('Enter', { repeats: 3 })
    expect(await events(page)).toEqual(['copy e0'])
    expect(await text(page, '[role=row]:first-child')).toMatch(/Code copied\. It changes in \d+ seconds?\./)
    expect(await spoken(page)).toMatch(/^Code copied\. It changes in \d+ seconds?\.$/)
  })

  it('copies the first match of the search with Enter', async () => {
    const page = await openPopup('list')
    await page.type('goog')
    await page.key('Enter')
    expect(await events(page)).toEqual(['copy e1'])
  })

  it('moves through the rows with the arrow keys, and stays in the search field', async () => {
    const page = await openPopup('plain')
    await page.key('ArrowUp')
    expect(await current(page)).toBe('Copy code for Cloudflare, alex@example.com')
    await page.key('ArrowDown')
    await page.key('ArrowDown')
    expect(await current(page)).toBe('Copy code for Dropbox, alex@example.com')
    await page.key('ArrowUp')
    expect(await current(page)).toBe('Copy code for Discord, alex')
    expect(await focused(page)).toBe(SEARCH)
    // As far as it goes, and always in sight
    await page.key('ArrowDown', { repeats: 30 })
    expect(await current(page)).toBe('Copy code for Reddit, alex_r')
    expect(await inSight(page, '[data-current]')).toBe(true)
    await page.key('Enter')
    expect(await events(page)).toEqual(['copy e9'])
  })

  it('goes back to the first match when the search changes', async () => {
    const page = await openPopup('list')
    await page.type('g')
    await page.key('ArrowDown')
    await page.key('ArrowDown')
    await page.key('ArrowDown')
    await page.key('ArrowDown')
    // Still a match for what is typed next
    expect(await current(page)).toBe('Copy code for Google, alex+studio@example.com')
    await page.type('oo')
    expect(await current(page)).toBe('Copy code for Google, alex@example.com')
  })

  it('goes on from the current row with Tab, and past all others', async () => {
    const page = await openPopup('list')
    const stops: string[] = []
    for (let i = 0; i < 3; i++) {
      await page.key('Tab')
      stops.push(await focused(page))
    }
    expect(stops).toEqual([
      'Show code for GitHub, alex@example.com',
      'Fill on github.com: GitHub, alex@example.com',
      'Codes',
    ])
    await page.key('Tab', { shift: true })
    await page.key('Tab', { shift: true })
    await page.key('ArrowDown')
    await expect.poll(() => focused(page)).toBe('Show code for Cloudflare, alex@example.com')
    await page.key('Tab')
    expect(await focused(page)).toBe('Codes')
  })

  it('goes from the search to the tabs when there is no current row', async () => {
    const page = await openPopup('plain')
    await page.key('Tab')
    expect(await focused(page)).toBe('Codes')
    // The tabs keep the focus, for their own arrow keys.
    await page.key('ArrowRight')
    await expect.poll(() => text(page, '[role=grid] b')).toMatch(/^GitHub \| Home router/)
    expect(await focused(page)).toBe('Passwords')
  })

  it('clears a search with Escape, and closes with the next one', async () => {
    const page = await openPopup('list')
    await page.type('maps')
    await page.key('Escape')
    await settle(page)
    expect(await query(page)).toBe('')
    expect(await focused(page)).toBe(SEARCH)
    expect(await current(page)).toBe(GITHUB)
    await page.key('Escape')
    await page.closed()
  })

  it('leaves the keys to a keyboard that puts a word together', async () => {
    const page = await openPopup('list')
    await page.type('g')
    const taken = await page.eval(() => ['Enter', 'ArrowDown', 'Escape'].map(key =>
      !document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', {
        key,
        isComposing: true,
        bubbles: true,
        cancelable: true,
      }))))
    expect(taken).toEqual([false, false, false])
    expect([await events(page), await query(page), await current(page)]).toEqual([[], 'g', GITHUB])
  })

  it('searches for a word that is still being put together', async () => {
    const page = await openPopup('list')
    await page.send('Input.imeSetComposition', { text: 'drop', selectionStart: 4, selectionEnd: 4 })
    await expect.poll(() => current(page)).toBe('Copy code for Dropbox, alex@example.com')
    expect(await query(page)).toBe('drop')
    await page.type('drop')
    await settle(page)
    expect([await query(page), await current(page)]).toEqual(['drop', 'Copy code for Dropbox, alex@example.com'])
  })
})

describe('a row', () => {
  it('copies with a click anywhere but on its other buttons, and leaves the focus in the search', async () => {
    const page = await open('list')
    const box = await page.eval(() => {
      const { x, y, width, height } = document.querySelector('[role=row] [role=gridcell]')!.parentElement!.getBoundingClientRect()
      return { x, y, width, height }
    })
    const eye = await page.eval(() => document.querySelector('[role=row] [aria-label^=Show]')!.getBoundingClientRect().y)
    let clicks = 0
    // The edges, the icon, the name and the dots
    for (const [x, y] of [
      [2, eye - box.y + 4],
      [20, eye - box.y + 10],
      [70, eye - box.y + 6],
      [box.width - 90, eye - box.y + 10],
      [box.width / 2, 3],
      [box.width - 3, eye - box.y + 10],
    ] as const) {
      for (const type of ['mousePressed', 'mouseReleased']) {
        await page.send('Input.dispatchMouseEvent', {
          type,
          x: box.x + x,
          y: box.y + y,
          button: 'left',
          clickCount: 1,
        })
      }
      expect(await events(page), `${x}, ${y}`).toHaveLength(++clicks)
    }
    expect(new Set(await events(page))).toEqual(new Set(['copy e0']))
    expect(await focused(page)).toBe(SEARCH)
  })

  it('hides its code at first, and never lets it be spoken', async () => {
    const page = await open('list')
    expect(await text(page)).not.toMatch(/\d{3} \d{3}/)
    await press(page, 'Show code for GitHub, alex@example.com')
    expect(await text(page)).toContain('101 580')
    expect(await events(page)).toEqual([])
    const names = await heard(page)
    expect(names).toContain(GITHUB)
    expect(names).not.toMatch(/101 ?580/)
    await press(page, 'Hide code for GitHub, alex@example.com')
    expect(await text(page)).not.toContain('101 580')
  })

  it('shows all codes if the user wants that, still unspoken', async () => {
    const page = await open('shown')
    expect(await text(page)).toContain('101 580')
    expect(await text(page)).toContain('837 028')
    expect(await heard(page)).not.toMatch(/\d{3} \d{3}|101580/)
    expect(await text(page)).toMatch(/30s codes change in \d+s/)
    expect(await text(page)).toMatch(/alex@example\.com · \d+s left/)
    // Without a code of another period in sight, the text is the short one.
    await page.type('git')
    expect(await text(page)).toMatch(/New codes in \d+s/)
  })

  it('shows no code that has changed since', async () => {
    const page = await open('late')
    expect(await text(page)).not.toMatch(/\d{3} \d{3}/)
    await press(page, 'Show code for GitHub, alex@example.com')
  })

  it('shows a whole password, and hides it again', async () => {
    const page = await open('passwords')
    await press(page, 'Show password for GitHub, alex@example.com')
    expect(await text(page, '[data-secret]')).toMatch(/^mock-password-.*end$/)
    expect(await cutOff(page)).toEqual([])
    expect(await page.eval(() => [
      ...document.querySelectorAll('[role=grid] button'),
    ].map(button => button.ariaLabel ?? button.textContent).join())).not.toContain('mock')
    await press(page, 'Hide password for GitHub, alex@example.com')
    expect(await text(page, '[data-secret]')).toBe('')
  })

  it('says that copying failed, and tries again', async () => {
    const page = await open('copy-refused')
    await page.key('Enter')
    expect(await text(page)).toContain('Couldn’t copy the code.')
    expect(await text(page)).not.toContain('copied')
    expect(await spoken(page)).toBe('Couldn’t copy the code.')
    await press(page, 'Try again')
    expect(await events(page)).toEqual(['copy e0', 'copy e0'])
  })

  it.each(['none', 'active'])('is marked when Enter copies it, more than under the mouse, with forced colours: %s', async (forced) => {
    const page = await open('plain')
    await page.send('Emulation.setEmulatedMedia', {
      features: [
        { name: 'forced-colors', value: forced },
      ],
    })
    // The second row has no ground of its own in Compact.
    const second = '[role=row]:nth-child(2) > div'
    const look = () => page.eval((selector) => {
      const { backgroundColor, outlineStyle } = getComputedStyle(document.querySelector(selector)!)
      return [backgroundColor, outlineStyle]
    }, second)
    const plain = await look()
    await page.hover(`${second} [role=gridcell]`)
    const [ground, edge] = await look()
    expect(edge).toBe('none')
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1100, y: 800 })
    expect(await look()).toEqual(plain)
    await page.key('ArrowDown')
    await page.key('ArrowDown')
    expect(await look()).toEqual([ground, 'solid'])
  })

  it('names the website on Fill, also while searching, and says "Filled" only afterwards', async () => {
    const page = await open('list')
    await page.type('git')
    expect(await text(page, '[role=row]:first-child')).toContain('Fill on github.com')
    expect(await text(page, '[role=grid]')).not.toMatch(/Fill.*Fill/)
    await page.click('[role=row] .w-full[tabindex="0"]')
    expect(await events(page)).toEqual(['fill e0'])
    expect(await text(page)).not.toContain('Filled')
    await expect.poll(() => text(page)).toContain('Filled on github.com.')
  })

  it('shows every subdomain and the port', async () => {
    const page = await open('long-address')
    expect(await text(page, '[role=row] [aria-disabled], [role=row] .w-full[tabindex="0"]')).toContain('Fill on login.development.western-region.engineering.example.org:8443')
    expect(await cutOff(page)).toEqual([])
  })

  it('draws names of every script, and markup as text', async () => {
    const page = await open('names')
    const shown = await text(page)
    for (const name of [
      'Ngân hàng Đông Á',
      'البنك الوطني',
      '<img src=x onerror=alert(1)>',
      '<b>alex</b>',
      'No name',
      '👨‍👩‍👧‍👦',
    ])
      expect(shown).toContain(name)
    expect(await page.eval(() => document.querySelectorAll('[role=grid] img').length)).toBe(0)
    expect(await heard(page)).toContain('Copy code for البنك الوطني, ليلى@example.com')
    await page.type('ngan hang')
    expect(await current(page)).toBe('Copy code for Ngân hàng Đông Á, chị Ánh')
  })

  it('shows the first letter of the name for an icon that it does not know', async () => {
    const page = await open('names')
    const tiles = await page.eval(() => [
      ...document.querySelectorAll('[role=row] .size-tile'),
    ].map(tile => tile.textContent.trim()))
    expect(tiles).toEqual(['?', '<', '👨‍👩‍👧‍👦', 'L', 'N', 'ا'])
  })

  it('says when a token expires', async () => {
    const page = await open('tokens')
    expect(await text(page)).toMatch(/npm publish ci · Expire[sd] 1 Mar/)
    expect(await heard(page)).toMatch(/Copy token for npm publish, ci\. Expire[sd] 1 Mar/)
  })
})

describe('1,000 entries', () => {
  it('begin with 20 in the first frame', async () => {
    const page = await browser.page('about:blank')
    await page.send('Page.enable')
    await page.send('Page.addScriptToEvaluateOnNewDocument', {
      source: `globalThis.frames = []
        requestAnimationFrame(function count() {
          frames.push(document.querySelectorAll('[role=row]').length)
          requestAnimationFrame(count)
        })`,
    })
    await page.send('Page.navigate', {
      url: browser.url(at('many')),
    })
    await expect.poll(() => page.eval(() => document.querySelectorAll('[role=row]').length).catch(() => 0)).toBe(1000)
    const counts = await page.eval(() => [
      ...new Set((globalThis as any).frames as number[]),
    ].filter(Boolean))
    expect(counts[0]).toBe(20)
    expect(await current(page)).toBe('Copy code for Entry 501, alex+3@example.com')
    await page.close()
  })

  it('begin with 20 also when they come later, or a search ends', async () => {
    const page = await open('empty')
    // After all that a frame does, and just before it is painted: when the size of something has changed
    await page.eval(() => {
      const probe = document.body.appendChild(document.createElement('div'))
      probe.style.position = 'fixed'
      let frames = 0
      requestAnimationFrame(function next() {
        probe.style.height = `${++frames % 2 + 1}px`
        requestAnimationFrame(next)
      })
      const painted: number[] = []
      Object.assign(globalThis, { painted })
      new ResizeObserver(() => painted.push(document.querySelectorAll('[role=row]').length)).observe(probe)
    })
    const painted = () => page.eval(() => [
      ...new Set((globalThis as any).painted as number[]),
    ])
    await set(page, 'entries', states.many!.entries)
    await expect.poll(painted).toContain(1000)
    expect((await painted()).filter(Boolean).slice(0, 2)).toEqual([20, 120])

    await page.type('entry 77')
    await expect.poll(() => page.eval(() => document.querySelectorAll('[role=row]').length)).toBe(19)
    await settle(page)
    await page.eval(() => {
      (globalThis as any).painted.length = 0
    })
    await page.key('Escape')
    await expect.poll(painted).toContain(1000)
    expect((await painted()).filter(count => count > 19).slice(0, 2)).toEqual([20, 120])
  })

  it('can be searched and walked through at once', async () => {
    const page = await open('many')
    await page.type('entry 77')
    expect(await current(page)).toBe('Copy code for Entry 77, alex+6@example.com')
    await page.key('Escape')
    // Faster than the rows are drawn
    await page.key('ArrowDown', { repeats: 60 })
    expect(await current(page)).toBe('Copy code for Entry 61, alex+4@example.com')
  })
})

describe('around the list', () => {
  it('offers a first step in an empty vault, which is not the same as no match', async () => {
    const page = await open('empty')
    expect(await text(page)).toContain('No codes in Personal yet')
    await press(page, 'Scan this page')
    await press(page, 'Passwords')
    expect(await text(page)).toContain('No passwords in Personal yet')
    await press(page, 'Add a password')
    expect(await events(page)).toEqual(['scan', 'add'])

    const none = await open('none')
    expect(await text(none)).toContain('No matching codes')
    await press(none, 'Clear search')
    expect(await query(none)).toBe('')
    expect(await focused(none)).toBe(SEARCH)
  })

  it('offers nothing to add in a vault that can only be read', async () => {
    const page = await open('read-only')
    expect(await text(page)).toContain('can only be read')
    expect(await heard(page)).not.toMatch(/scan/i)
  })

  it('says what the backup lacks', async () => {
    const page = await open('behind')
    await press(page, '3 entries are not in your backup')
    expect(await events(page)).toEqual(['backup'])
    expect(await text(await open('list'))).toContain('Not backed up')
    expect(await text(await open('shown'))).not.toMatch(/back(?:ed )?up/i)
  })

  it('leads to another vault with one line', async () => {
    const page = await open('other-vault')
    await press(page, 'Work has an entry for signin.example.com')
    expect(await events(page)).toEqual(['switch 2'])
  })

  it('switches the vault with the keyboard', async () => {
    const page = await openPopup('list')
    await page.eval(() => document.querySelector<HTMLElement>('h1 button')!.focus())
    await page.key('Enter')
    await expect.poll(() => isOpen(page, '[role=menu]')).toBe(true)
    await page.key('Escape')
    await expect.poll(() => isOpen(page, '[role=menu]')).toBe(false)
    await settle(page)
    await page.key('Enter')
    await expect.poll(() => isOpen(page, '[role=menu]')).toBe(true)
    await settle(page)
    expect(await text(page, '[role=menu]')).toBe('01 Personal Unlocked 02 Work Unlocked')
    await page.key('ArrowDown')
    await page.key('Enter')
    await expect.poll(() => events(page)).toEqual(['switch 2'])
    await settle(page)
    expect(await focused(page)).toBe(SEARCH)
    expect(await text(page, 'h1')).toContain('02 Work')
  })

  it('shows neither number nor menu with one vault', async () => {
    expect(await text(await open('plain'), 'h1')).toBe('Personal')
  })

  it('has a way on for every problem', async () => {
    const page = await open('filling-problems')
    expect(await spoken(page)).toContain('This page has a part from login.other.example that y3p can’t fill.')
    for (const button of [
      'Check this page',
      'OK',
      'OK',
      'OK',
      'OK',
      'OK',
      'OK',
    ])
      await press(page, button)
    expect(await events(page)).toEqual([
      'act noAnswer',
      'dismiss noField',
      'dismiss nothingForPage',
      'dismiss closedPage',
      'dismiss notSecure',
      'dismiss otherPart',
      'dismiss noAccess',
    ])
    const others = await open('other-problems')
    for (const button of [
      'Export a backup',
      'Clear it now',
      'Write it again',
      'Try again',
    ])
      await press(others, button)
    expect(await events(others)).toEqual([
      'act mayBeRemoved',
      'act notCleared',
      'act noSecondCopy',
      'act oldPasswordOpens',
    ])
    expect(await text(await open('page-changed'))).toContain('The page changed. Nothing was filled.')
  })

  it('shows a new problem also far down the list', async () => {
    const page = await open('many')
    await page.key('ArrowDown', { repeats: 30 })
    expect(await inSight(page, '[role=row]')).toBe(false)
    await set(page, 'problems', [
      { type: 'pageChanged' },
    ])
    await expect.poll(() => text(page)).toContain('The page changed. Nothing was filled.')
    await expect.poll(() => inSight(page, '[data-problem]')).toBe(true)
  })

  it('asks before it remembers a website, and does not take the focus', async () => {
    const page = await openPopup('remember')
    expect(await text(page, '[role=group]')).toBe('Allow filling My bank on bank.example? Allow Not now')
    expect(await spoken(page)).toBe('Allow filling My bank on bank.example?')
    expect(await focused(page)).toBe(SEARCH)
    await page.key('Tab')
    expect(await focused(page)).toBe('Allow')
    await page.key('Enter')
    expect(await events(page)).toEqual(['allow'])
  })

  it('has no as the main answer if the entry is for another website', async () => {
    const page = await openPopup('remember-other')
    expect(await text(page, '[role=group]')).toBe('Allow filling GitHub on github.com.login.example:8443? This entry is for github.com. Don’t allow Allow')
    await page.key('Tab')
    await page.key('Enter')
    expect(await events(page)).toEqual(['refuse'])
  })

  it('takes the focus if the page is to be filled: another Enter is a yes, but not one that is held', async () => {
    const page = await openPopup('choose-new')
    expect(await text(page, '[role=group]')).toBe('Allow filling My bank on bank.example? Allow and fill Fill once Not now')
    expect(await focused(page)).toBe('Allow and fill')
    await page.key('Enter')
    expect(await events(page)).toEqual(['allow'])
    await expect.poll(() => focused(page)).toBe(SEARCH)

    const held = await openPopup('choose-new')
    await held.eval(() => document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'Enter',
      repeat: true,
      bubbles: true,
      cancelable: true,
    })))
    await settle(held)
    expect(await events(held)).toEqual([])
    await held.key('Enter', { ctrl: true })
    expect(await events(held)).toEqual(['once'])

    const left = await openPopup('choose-new')
    await left.key('Escape')
    expect(await events(left)).toEqual(['refuse'])
    expect(await left.isOpen()).toBe(true)
  })

  it('takes nothing that was too fast for a yes if the entry is for another website', async () => {
    const page = await openPopup('choose-another')
    expect(await text(page, '[role=group]')).toMatch(/This entry is for github\.com\. Don’t allow Allow and fill Fill once$/)
    expect(await focused(page)).toBe('Don’t allow')
    // The focus went past the warning.
    expect(await spoken(page)).toContain('This entry is for github.com.')
    await page.key('Enter', { ctrl: true })
    await page.eval(() => {
      // As if no time had passed, however slow the computer is
      const { now } = performance
      performance.now = () => 0
      document.querySelectorAll<HTMLElement>('[role=group] button').forEach((button, index) => index && button.click())
      performance.now = now
    })
    expect(await events(page)).toEqual([])
    await expect.poll(async () => {
      await page.click('[role=group] button:nth-of-type(3)')
      return (await events(page)).length
    }).toBe(1)
    expect(await events(page)).toEqual(['once'])
  })

  it('says whether Ctrl was held', async () => {
    const page = await openPopup('choose-to-fill')
    await page.key('Enter', { ctrl: true })
    await page.click('[role=row]:nth-child(2) b', { ctrl: true })
    await page.click('[role=row]:nth-child(2) b')
    const [first, second, third] = await events(page)
    expect([first, second?.split(' ')[0], third?.split(' ')[0]]).toEqual(['copyWithCtrl e0', 'copyWithCtrl', 'copy'])
  })
})

describe('a scanned code', () => {
  it('is copied only after it is saved', async () => {
    const page = await openPopup('scanned')
    await expect.poll(() => page.eval(() => (document.activeElement as HTMLInputElement).value)).toBe('GitHub')
    expect(await text(page)).toContain('Add code to Personal')
    expect(await text(page)).not.toMatch(/copied|•••/)
    await page.key('Enter')
    expect(await events(page)).toEqual(['save {"name":"GitHub","account":"alex+new@example.com","websites":[{"address":"https://github.com","subdomains":false}]} 1'])
    await expect.poll(() => text(page)).toContain('Saved in Personal. Click to copy the code.')
    expect(await spoken(page)).toContain('Saved in Personal.')
    expect(await current(page)).toBe('Copy code for GitHub, alex+new@example.com')
    await expect.poll(() => focused(page)).toBe(SEARCH)
    await page.key('Enter')
    expect((await events(page))[1]).toBe('copy e99')
  })

  it('is chosen in the list, also after a search for something else', async () => {
    const page = await open('scanned')
    await set(page, 'query', 'maps')
    await press(page, 'Save')
    await expect.poll(() => text(page)).toContain('Saved in Personal. Click to copy the code.')
    expect(await query(page)).toBe('')
    expect(await current(page)).toBe('Copy code for GitHub, alex+new@example.com')
    // A search that finds it can stay.
    const other = await open('scanned')
    await set(other, 'query', 'new')
    await press(other, 'Save')
    await expect.poll(() => text(other)).toContain('Saved in Personal. Click to copy the code.')
    expect(await query(other)).toBe('new')
  })

  it('is in sight among 1,000 entries', async () => {
    const page = await open('scanned')
    // Without the one that has the id of the new entry
    await set(page, 'entries', states.many!.entries!.filter(({ id }) => id !== 'e99'))
    await press(page, 'Save')
    await settle(page)
    expect(await current(page)).toBe('Copy code for GitHub, alex+new@example.com')
    expect(await inSight(page, '[data-current]')).toBe(true)
  })

  it('has a problem with saving in sight, also when it stands far down the list', async () => {
    const page = await open('scanned')
    await page.eval(() => (document.activeElement as HTMLInputElement).select())
    await page.type('Zoo')
    await set(page, 'problems', [
      { type: 'noSecondCopy' },
    ])
    await press(page, 'Save')
    await expect.poll(() => text(page)).toContain('Saved in Personal.')
    await settle(page)
    expect(await current(page)).toBe('Copy code for Zoo, alex+new@example.com')
    expect(await inSight(page, '[data-problem]')).toBe(true)
  })

  it('needs a name, and is filled only where the user wants', async () => {
    const page = await open('scanned')
    await page.eval(() => (document.activeElement as HTMLInputElement).select())
    await page.type(' ')
    await page.key('Enter')
    expect(await text(page)).toContain('Type a name')
    expect(await events(page)).toEqual([])
    await page.type('Mine')
    await page.click('[role=checkbox]')
    await page.key('Tab')
    await press(page, 'Save')
    expect(await events(page)).toEqual(['save {"name":" Mine","account":"alex+new@example.com","websites":[]} 1'])
  })

  it('stays when saving fails, and can be tried again in the chosen vault', async () => {
    const page = await open('scanned-failed')
    expect(await text(page)).toContain('Couldn’t save the code.')
    await page.click('[role=combobox]')
    await settle(page)
    await press(page, 'Work')
    await settle(page)
    await press(page, 'Try again')
    expect((await events(page))[0]).toMatch(/ 2$/)
    await press(await open('scanned'), 'Cancel')
  })
})

describe('the lock screen', () => {
  const password = (page: Page) => page.eval(() => {
    const field = document.querySelector<HTMLInputElement>('form input')!
    const { value, selectionStart, selectionEnd } = field
    return {
      value,
      selected: value.slice(selectionStart!, selectionEnd!),
      hasFocus: field === document.activeElement,
    }
  })

  it('just says "Unlock" with one vault, and unlocks with Enter', async () => {
    const page = await openPopup('locked')
    expect(await text(page, 'h1')).toBe('Unlock')
    expect(await text(page)).toContain('Your vault is encrypted on this device.')
    expect((await password(page)).hasFocus).toBe(true)
    await page.key('Enter')
    expect(await events(page)).toEqual([])
    await page.type('right')
    await page.key('Enter')
    expect(await events(page)).toEqual(['unlock right 30'])
    expect(await text(page, 'form')).toContain('Unlocking')
    // Not twice
    await page.key('Enter')
    await expect.poll(() => text(page, 'h1')).toBe('Personal')
    expect(await events(page)).toEqual(['unlock right 30'])
    expect(await focused(page)).toBe(SEARCH)
  })

  it('says each time that the password is wrong, and lets it be typed again', async () => {
    const page = await openPopup('locked')
    for (const typed of ['wrong', 'other']) {
      await page.type(typed)
      await page.key('Enter')
      await expect.poll(() => password(page)).toEqual({ value: typed, selected: typed, hasFocus: true })
      await expect.poll(() => text(page)).toContain('Couldn’t unlock. Check the password.')
    }
    expect(await spoken(page)).toContain('Couldn’t unlock. Check the password. | Couldn’t unlock. Check the password.')
  })

  it('says why it could not check a password', async () => {
    const page = await openPopup('locked-failed')
    expect(await text(page)).toContain('Couldn’t unlock Another y3p page is using this vault.')
    expect(await spoken(page)).toContain('Couldn’t unlock. Another y3p page is using this vault.')
    await page.type('right')
    await page.key('Enter')
    await expect.poll(() => text(page)).not.toContain('Another y3p page')
  })

  it('leads to the full page while there is no vault', async () => {
    const page = await openPopup('no-vault')
    await press(page, 'Set up y3p')
    expect(await events(page)).toEqual(['openPage'])
  })

  it('waits after too many wrong passwords', async () => {
    const page = await openPopup('locked-wrong')
    expect(await text(page)).toContain('Couldn’t unlock. Check the vault and password.')
    await page.type('right')
    await page.key('Enter')
    await press(page, 'Try again in 8 seconds')
    expect(await events(page)).toEqual([])
  })

  it('tells locked vaults apart by number, or by name if the user wants that', async () => {
    const page = await openPopup('locked-two')
    expect(await text(page, 'h1')).toMatch(/^Unlock Vault 02/)
    expect(await text(page)).toContain('Vault names appear after you unlock them.')
    await page.type('for the other vault')
    await page.click('h1 button')
    await settle(page)
    expect(await text(page, '[role=menu]')).toBe('Vault 01 Locked Vault 02 Locked')
    await press(page, 'Vault 01 Locked')
    await settle(page)
    expect(await events(page)).toEqual(['switch 1'])
    expect(await text(page, 'h1')).toMatch(/^Unlock Vault 01/)
    expect(await password(page)).toEqual({ value: '', selected: '', hasFocus: true })

    expect(await text(await open('locked-named'), 'h1')).toMatch(/^Unlock Work/)
  })

  it('gives when to ask again, and the way with a kit code', async () => {
    const page = await openPopup('locked')
    await page.click('[role=combobox]')
    await settle(page)
    await press(page, 'Every time')
    await settle(page)
    await page.click('form input')
    await page.type('wrong')
    await page.key('Enter')
    await press(page, 'Use a recovery kit code')
    expect(await events(page)).toEqual(['unlock wrong everyTime', 'recover'])
  })

  it('is spoken when a vault is locked', async () => {
    const page = await openPopup('list')
    await press(page, 'Lock Personal')
    expect(await events(page)).toEqual(['lock'])
    await expect.poll(async () => (await password(page)).hasFocus).toBe(true)
    expect(await spoken(page)).toContain('Personal is locked')
  })
})

describe('with text of 200%', () => {
  let profile: string
  let large: Browser
  beforeAll(async () => {
    profile = mkdtempSync(path.join(tmpdir(), 'y3p-chrome-'))
    mkdirSync(path.join(profile, 'Default'))
    writeFileSync(path.join(profile, 'Default/Preferences'), JSON.stringify({
      webkit: {
        webprefs: { default_font_size: 32 },
      },
    }))
    large = await start({ profile })
  })
  afterAll(async () => {
    await large?.close()
    rmSync(profile, { recursive: true, force: true })
  })

  it.each(Object.keys(states))('cuts nothing off: %s', async (state) => {
    const page = await open(state, large)
    await settle(page)
    expect(await page.eval(() => {
      const box = document.querySelector('main')!
      return [
        Number.parseFloat(getComputedStyle(document.body).fontSize),
        box.offsetWidth,
        box.offsetHeight,
        box.scrollWidth,
        box.scrollHeight,
      ]
    })).toEqual([
      { calm: 30, compact: 28, large: 34 }[inject('look')],
      420,
      560,
      420,
      560,
    ])
    expect(await cutOff(page)).toEqual([])
    // The list keeps some room, also above the question about a website.
    const room = await page.eval(() => document.querySelector('[role=grid]')?.parentElement!.clientHeight ?? 560)
    expect(room).toBeGreaterThan(80)
    await page.close()
  })
})

it('gives accounts under the same name the whole row, below the code', async () => {
  const page = await open('list')
  const rows = await page.eval(() => [
    ...document.querySelectorAll('[role=grid] [role=row]'),
  ].filter(row => row.querySelector('b')!.textContent.trim() === 'Google').map((row) => {
    const [name, account] = [
      ...row.querySelectorAll('bdi'),
    ].map(element => element.getBoundingClientRect())
    return account!.top >= name!.bottom - 4
  }))
  expect(rows).toEqual([true, true])
  await page.close()
})
