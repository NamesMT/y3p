import type { Browser, Page } from '@local/browser-tests'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { focused, inLook, isOpen, LAYERS, openPopup, settle, start } from './helpers'

// The keyboard, the focus and what is spoken, on the page `dev/popup.html`.

const undo = '[data-toasts] li button'

let browser: Browser
beforeAll(async () => {
  browser = await start()
})
afterAll(() => browser?.close())

// The control for all tests of Escape below.
it('closes the popup with Escape when nothing is open', async () => {
  const popup = await openPopup(browser)
  await popup.key('Escape')
  await popup.closed()
})

describe.each(['the popup', 'a page'])('in %s', (place) => {
  let page: Page
  beforeEach(async () => {
    page = place === 'a page'
      ? await browser.page(inLook('popup.html'))
      : await openPopup(browser)
  })
  // A popup that is gone fails the test here too.
  afterEach(() => page.close())

  const names = () => page.eval(() => [
    ...document.querySelectorAll('#list b'),
  ].map(name => name.textContent))
  const value = (id: string) => page.eval(id => (document.getElementById(id) as HTMLInputElement).value, id)
  const focus = (selector: string) => page.eval(selector => document.querySelector<HTMLElement>(selector)!.focus(), selector)
  async function opened(selector: string) {
    await expect.poll(() => isOpen(page, selector)).toBe(true)
    // Reka UI takes no click beside a layer in the first milliseconds.
    await settle(page)
  }
  const closed = (selector: string) => expect.poll(() => isOpen(page, selector)).toBe(false)
  const hasFocus = (name: string) => expect.poll(() => focused(page)).toBe(name)

  describe('escape', () => {
    it.each([
      ['a menu', '[role=menu]', 'vault'],
      ['a select', '[role=listbox]', 'ask'],
      ['a dialog', '[role=dialog]', 'add'],
    ])('closes only %s, and the focus goes back', async (_, layer, button) => {
      await page.click(`#${button}`)
      await opened(layer)
      await page.key('Escape')
      await closed(LAYERS.replace('[data-tooltip]', 'none'))
      await hasFocus(button)
      await settle(page)
      expect(await page.isOpen()).toBe(true)
    })

    it('closes only a tooltip', async () => {
      await page.hover('#lock')
      await opened('[data-tooltip]')
      await page.key('Escape')
      await closed('[data-tooltip]')
      await settle(page)
      expect(await page.isOpen()).toBe(true)
    })

    it.each([
      ['a menu', '[role=menu]', 'more'],
      ['a select', '[role=listbox]', 'kind'],
    ])('closes only %s in a dialog', async (_, layer, button) => {
      await page.click('#add')
      await page.click(`#${button}`)
      await opened(layer)
      await page.key('Escape')
      await closed(layer)
      await hasFocus(button)
      expect(await isOpen(page, '[role=dialog]')).toBe(true)
    })

    it('closes only a tooltip in a dialog', async () => {
      await page.click('#add')
      await page.hover('#tip')
      await opened('[data-tooltip]')
      await page.key('Escape')
      await closed('[data-tooltip]')
      await settle(page)
      expect(await isOpen(page, '[role=dialog]')).toBe(true)
    })

    it('brings back the button that opened a dialog by keyboard', async () => {
      await focus('#add')
      await page.key('Enter')
      await opened('[role=dialog]')
      await hasFocus('name')
      await page.key('Escape')
      await closed('[role=dialog]')
      await hasFocus('add')
    })

    it('loses no text, however often it comes', async () => {
      await page.click('#add')
      await page.click('#name')
      await page.type('My bank')
      for (const asks of [
        true,
        false,
        true,
        false,
        true,
        false,
        true,
        false,
      ]) {
        await page.key('Escape')
        await expect.poll(() => isOpen(page, '[role=alertdialog]')).toBe(asks)
        await settle(page)
        expect(await value('name')).toBe('My bank')
        expect(await focused(page)).toBe(asks ? 'Keep editing' : 'name')
      }
      await page.key('Escape')
      await page.click('#discard')
      await closed('[role=dialog], [role=alertdialog]')
      await hasFocus('add')
    })

    it('loses no text while it is held down', async () => {
      await page.click('#add')
      await page.click('#name')
      await page.type('My bank')
      await page.key('Escape', { repeats: 30 })
      await settle(page)
      expect(await value('name')).toBe('My bank')
    })
  })

  it.each(['its X', 'a click beside it'])('lets a dialog ask when it is closed with %s', async (how) => {
    await page.click('#add')
    await opened('[role=dialog]')
    await page.click('#name')
    await page.type('My bank')
    if (how === 'its X') {
      await page.click('[role=dialog] button[aria-label=Close]')
    }
    else {
      for (const type of ['mousePressed', 'mouseReleased']) {
        await page.send('Input.dispatchMouseEvent', {
          type,
          x: 4,
          y: 4,
          button: 'left',
          clickCount: 1,
        })
      }
    }
    await opened('[role=alertdialog]')
    expect(await value('name')).toBe('My bank')
  })

  describe('a menu', () => {
    it.each([
      ['vault', 'click', 'add'],
      ['vault', 'keyboard', 'add'],
      ['options', 'click', 'find'],
      ['options', 'keyboard', 'find'],
    ])('lets Tab go on from its button %s, opened by %s', async (button, how, next) => {
      if (how === 'click') {
        await page.click(`#${button}`)
      }
      else {
        await focus(`#${button}`)
        await page.key('ArrowDown')
      }
      await opened('[role=menu]')
      await page.key('Tab')
      await closed('[role=menu]')
      await settle(page)
      expect(await focused(page)).toBe(next)
    })

    it('lets Shift and Tab go back from its button', async () => {
      await page.click('#add')
      await page.click('#more')
      await opened('[role=menu]')
      await page.key('Tab', { shift: true })
      await closed('[role=menu]')
      await settle(page)
      expect(await focused(page)).toBe('kind')
      expect(await isOpen(page, '[role=dialog]')).toBe(true)
    })

    const dialog = { layer: '[role=dialog]', item: 'first', start: 'name' }
    const question = { layer: '[role=alertdialog]', item: 'last', start: 'Keep it' }
    it.each([
      { ...dialog, how: 'click' },
      { ...dialog, how: 'Enter' },
      { ...question, how: 'click' },
      { ...question, how: ' ' },
    ] as const)('has the focus again after $layer that its item opened by "$how"', async ({ layer, item, start, how }) => {
      if (how === 'click') {
        await page.click('#options')
        await opened('[role=menu]')
        await page.click(`[role=menuitem]:${item}-child`)
      }
      else {
        await focus('#options')
        await page.key('ArrowDown')
        await opened('[role=menu]')
        await page.key(item === 'first'
          ? 'Home'
          : 'End')
        await page.key(how)
      }
      await opened(layer)
      await closed('[role=menu]')
      expect(await focused(page)).toBe(start)
      await page.key('Escape')
      await closed(layer)
      await hasFocus('options')
    })

    it('has the focus again after a question over a dialog', async () => {
      await page.click('#add')
      await page.click('#more')
      await opened('[role=menu]')
      await page.click('[role=menuitem]:last-child')
      await opened('[role=alertdialog]')
      await page.key('Escape')
      await closed('[role=alertdialog]')
      await hasFocus('more')
      expect(await isOpen(page, '[role=dialog]')).toBe(true)
    })

    it('chooses with the keyboard', async () => {
      await focus('#vault')
      await page.key('Enter')
      await opened('[role=menu]')
      await hasFocus('Personal')
      await page.key('ArrowDown')
      await page.key('Enter')
      await closed('[role=menu]')
      await expect.poll(() => page.eval(() => document.querySelector('#vault')!.textContent.trim())).toBe('Work')
      await hasFocus('vault')
    })

    it('only closes by a click beside it', async () => {
      const before = await names()
      await page.click('#vault')
      await opened('[role=menu]')
      // Far below the menu, on a button that deletes
      await page.click('#list li:nth-child(5) button:last-child')
      await closed('[role=menu]')
      await settle(page)
      expect(await names()).toEqual(before)
      await hasFocus('vault')

      // And the next click does what it should.
      await page.click('#list li:nth-child(5) button:last-child')
      await expect.poll(names).not.toEqual(before)
    })

    it('only closes by a click beside it in a dialog', async () => {
      await page.click('#add')
      await page.click('#more')
      await opened('[role=menu]')
      await page.click('#notify')
      await closed('[role=menu]')
      await settle(page)
      expect(await isOpen(page, '[role=dialog]')).toBe(true)
      expect(await page.eval(undo => !!document.querySelector(undo), undo)).toBe(false)
    })
  })

  describe('a select', () => {
    const chosen = () => page.eval(() => document.querySelector('#ask')!.textContent.trim())

    it('opens on the chosen item, and chooses with the keyboard', async () => {
      await page.click('#ask')
      await hasFocus('30 minutes')
      await page.key('ArrowDown')
      await hasFocus('1 hour')
      await page.key('Enter')
      await expect.poll(chosen).toBe('1 hour')
      await hasFocus('ask')
    })

    it('only closes by a click beside it', async () => {
      await page.click('#ask')
      await opened('[role=listbox]')
      await page.click('#add')
      await closed('[role=listbox]')
      await settle(page)
      expect(await isOpen(page, LAYERS)).toBe(false)
      expect(await chosen()).toBe('30 minutes')
    })
  })

  describe('a toast', () => {
    const isThere = () => page.eval(undo => !!document.querySelector(undo), undo)
    const gone = () => expect.poll(isThere).toBe(false)
    /** The first one is loaded only now. */
    const comes = () => expect.poll(isThere).toBe(true)
    const textOf = (size: string) => page.eval((size) => {
      document.documentElement.style.fontSize = size
    }, size)
    /** Everything that a screen reader is told about changes of. */
    async function live(): Promise<string[]> {
      const { nodes } = await page.send('Accessibility.getFullAXTree')
      const name = (id: string): string => {
        const { name: own, childIds } = nodes.find(({ nodeId }: any) => nodeId === id)
        return [
          own?.value,
          ...childIds.map(name),
        ].filter(Boolean).join(' ')
      }
      return nodes
        .filter(({ ignored, properties }: any) => !ignored && properties?.some((property: any) =>
          property.name === 'live' && property.value.value !== 'off'))
        .flatMap(({ nodeId }: any) => name(nodeId) || [])
    }

    it('brings back what was deleted, and is spoken once', async () => {
      const before = await names()
      await page.click('#list li:nth-child(2) button:last-child')
      await expect.poll(names).toEqual(before.toSpliced(1, 1))
      // Reka's own text would come a moment later.
      await settle(page)
      expect(await live()).toEqual([
        expect.stringContaining('Moved to trash'),
      ])
      await page.click(undo)
      await expect.poll(names).toEqual(before)
      await gone()
    })

    it('leaves the focus at the row after deleting and Undo by keyboard', async () => {
      const [, , third, fourth] = await names()
      await focus('#list li:nth-child(3) button:last-child')
      await page.key('Enter')
      await hasFocus(`Delete ${fourth}`)
      // The keys that are spoken
      await expect.poll(live).toEqual([
        expect.stringContaining('Undo: press F8, then Tab twice'),
      ])
      await comes()
      await page.key('F8')
      await page.key('Tab')
      await page.key('Tab')
      await hasFocus('Undo')
      await page.key('Enter')
      await hasFocus(`Delete ${third}`)
    })

    it('closes alone with Escape, and the focus goes back', async () => {
      await page.click('#list li:first-child button:last-child')
      await page.click('#find')
      await comes()
      await focus(undo)
      await page.key('Escape')
      await gone()
      await hasFocus('find')
      await settle(page)
      expect(await page.isOpen()).toBe(true)
    })

    // The control for the next test.
    it('goes away by itself', async () => {
      await page.click('#list li:first-child button:last-child')
      await settle(page)
      expect(await isThere()).toBe(true)
      await gone()
    })

    it('stays while Undo has the focus', async () => {
      await page.click('#list li:first-child button:last-child')
      await comes()
      await page.eval(undo => new Promise<void>((resolve) => {
        document.querySelector<HTMLElement>(undo)!.focus()
        setTimeout(resolve, 9000)
      }), undo)
      expect(await focused(page)).toBe('Undo')
    })

    it('can be reached, used and heard over a dialog', async () => {
      await page.click('#add')
      await page.click('#notify')
      await settle(page)
      expect(await live()).toEqual([
        expect.stringContaining('Saved a draft'),
      ])
      expect(await page.eval((undo) => {
        const button = document.querySelector(undo)!
        const { x, y, width, height } = button.getBoundingClientRect()
        return {
          isOnTop: document.elementFromPoint(x + width / 2, y + height / 2) === button,
          isHidden: !!button.closest('[aria-hidden=true]'),
        }
      }, undo)).toEqual({ isOnTop: true, isHidden: false })

      // `kind` and what follows it, then the toast and its button
      await page.click('#name')
      const passed: string[] = []
      while (passed.at(-1) !== 'Undo' && passed.length < 12) {
        await page.key('Tab')
        passed.push(await focused(page))
      }
      expect(passed).toContain('Undo')

      await page.click('#name')
      await page.key('F8')
      expect(await page.eval(() => !!document.activeElement!.closest('[data-toasts]'))).toBe(true)

      await page.click('#name')
      await focus(undo)
      await page.key('Escape')
      await gone()
      await hasFocus('name')
      expect(await isOpen(page, '[role=dialog]')).toBe(true)

      await page.click('#notify')
      await page.click(undo)
      await expect.poll(() => value('name')).toBe('undone')
      expect(await isOpen(page, '[role=dialog]')).toBe(true)
    })

    it.each([
      ['a dialog', '16px'],
      ['a dialog', '32px'],
      ['a question', '16px'],
      ['a question', '32px'],
    ])('stands at the top of %s, and over nothing in it, with text of %s', async (kind, size) => {
      await textOf(size)
      if (kind === 'a dialog') {
        await page.click('#add')
        await page.click('#notify')
      }
      else {
        await page.click('#list li:first-child button:last-child')
        await page.click('#options')
        await page.click('[role=menuitem]:last-child')
      }
      await opened('[role=dialog], [role=alertdialog]')
      await settle(page)
      const { toast, dialog, covered, buttons } = await page.eval(async () => {
        const box = (element: Element) => element.getBoundingClientRect()
        const dialog = document.querySelector('[role=dialog], [role=alertdialog]')!
        const toast = document.querySelector('[data-toasts] li')!
        const covered: string[] = []
        const buttons = [
          ...dialog.querySelectorAll('button'),
        ].filter(button => !toast.contains(button))
        for (const button of buttons) {
          button.scrollIntoView({ block: 'nearest' })
          const { left, top, right, bottom } = box(button)
          // Not in the corners, which are round
          for (const [x, y] of [
            [(left + right) / 2, top + 2],
            [(left + right) / 2, bottom - 2],
            [left + 2, (top + bottom) / 2],
            [right - 2, (top + bottom) / 2],
          ] as const) {
            if (!button.contains(document.elementFromPoint(x, y)))
              covered.push(`${button.ariaLabel ?? button.textContent.trim()} at ${x}, ${y}`)
          }
        }
        const { left, top, right, bottom } = box(toast)
        return {
          toast: { left, top, right, bottom },
          dialog: {
            left: box(dialog).left,
            top: box(dialog).top,
            right: box(dialog).right,
            title: box(dialog.querySelector('h2')!).top,
          },
          covered,
          buttons: buttons.length,
        }
      })
      expect(covered).toEqual([])
      expect(buttons).toBeGreaterThan(1)
      expect(toast.top).toBeGreaterThan(dialog.top)
      expect(toast.top).toBeLessThan(dialog.top + 16)
      expect(toast.left).toBeGreaterThan(dialog.left)
      expect(toast.right).toBeLessThan(dialog.right)
      expect(await cutOff(page)).toEqual([])
    })

    it.each(['16px', '32px'])('moves no button of a question when it goes away, with text of %s', async (size) => {
      await textOf(size)
      await page.click('#list li:first-child button:last-child')
      await page.click('#options')
      await page.click('[role=menuitem]:last-child')
      await opened('[role=alertdialog]')
      const boxes = () => page.eval(() => [
        ...document.querySelectorAll('[role=alertdialog] button'),
      ].filter(button => !button.closest('[data-toasts]')).map((button) => {
        const { x, y, width, height } = button.getBoundingClientRect()
        return {
          button: button.textContent.trim(),
          x,
          y,
          width,
          height,
        }
      }))
      await comes()
      const before = await boxes()
      expect(before).toHaveLength(2)
      await gone()
      await settle(page)
      expect(await boxes()).toEqual(before)
    })

    it.each([
      ['notify', '16px'],
      ['notify', '32px'],
      ['notes', '16px'],
      ['notes', '32px'],
      ['save', '16px'],
      ['save', '32px'],
    ])('leaves #%s in sight when that has the focus in a dialog, with text of %s', async (id, size) => {
      await textOf(size)
      await page.click('#add')
      await opened('[role=dialog]')
      for (let i = 0; i < 12 && await focused(page) !== id; i++)
        await page.key('Tab')
      expect(await focused(page)).toBe(id)
      // Not with the mouse, which would take the focus and scroll
      await page.eval(() => document.querySelector<HTMLElement>('#notify')!.click())
      await comes()
      await settle(page)
      const { control, visible } = await page.eval(() => {
        const edges = (element: Element) => {
          const { top, bottom } = element.getBoundingClientRect()
          return { top, bottom }
        }
        return {
          control: edges(document.activeElement!),
          visible: edges(document.querySelector('[role=dialog] > .overflow-y-auto')!),
        }
      })
      expect(await focused(page)).toBe(id)
      expect(control.top).toBeGreaterThanOrEqual(visible.top - 1)
      expect(control.bottom).toBeLessThanOrEqual(visible.bottom + 1)
    })

    it('stays when the dialog below it closes', async () => {
      await page.click('#add')
      await page.click('#notify')
      await comes()
      await page.click('#save')
      await closed('[role=dialog]')
      await settle(page)
      expect(await page.eval((undo) => {
        const button = document.querySelector(undo)!
        const { x, y, width, height } = button.getBoundingClientRect()
        return document.elementFromPoint(x + width / 2, y + height / 2) === button
      }, undo)).toBe(true)
    })
  })

  it('never checks the spelling of a text field, and offers no old entries', async () => {
    await page.click('#add')
    await opened('[role=dialog]')
    const fields = await page.eval(() => [
      ...document.querySelectorAll('input:not([type=checkbox], [type=radio]), textarea'),
    ]
      .map(field => [
        field.getAttribute('spellcheck'),
        field.getAttribute('autocomplete'),
      ]))
    expect(fields.length).toBeGreaterThan(3)
    expect(new Set(fields.map(String))).toEqual(new Set(['false,off']))
  })
})
