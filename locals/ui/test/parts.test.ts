import type { Browser, Page } from '@local/browser-tests'
import { readdirSync } from 'node:fs'
import path from 'node:path'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { focused, inLook, settle, start } from './helpers'

// Single parts, on the page `dev/index.html`. What opens something is in `keys.test.ts`.

let browser: Browser
let page: Page
beforeAll(async () => {
  browser = await start()
  page = await browser.page(inLook('index.html'))
})
afterAll(() => browser?.close())

/** What a screen reader gets of an element. */
async function spoken(selector: string) {
  const { result } = await page.send('Runtime.evaluate', { expression: `document.querySelector(${JSON.stringify(selector)})` })
  const { nodes: [node] } = await page.send('Accessibility.getPartialAXTree', { objectId: result.objectId, fetchRelatives: false })
  const properties = Object.fromEntries(node.properties.map(({ name, value }: any) => [name, value.value]))
  return {
    role: node.role.value,
    name: node.name.value,
    description: node.description?.value,
    value: node.value?.value,
    ...properties,
  }
}
const focus = (selector: string) => page.eval(selector => document.querySelector<HTMLElement>(selector)!.focus(), selector)
const text = (selector: string) => page.eval(selector => document.querySelector(selector)!.textContent.trim(), selector)

describe('a field', () => {
  it('joins the control to its label and hint, and says an error', async () => {
    expect(await spoken('#key')).toMatchObject({
      role: 'textbox',
      name: 'Setup key',
      description: 'The website shows it beside the QR code.',
      invalid: 'false',
    })
    await page.eval(() => {
      const input = document.querySelector<HTMLInputElement>('#key')!
      input.focus()
      input.value = ''
      input.dispatchEvent(new Event('input'))
      input.blur()
    })
    await expect.poll(() => spoken('#key')).toMatchObject({
      description: 'Type the setup key. The website shows it beside the QR code.',
      invalid: 'true',
    })
    expect(await text('[aria-live]')).toBe('Type the setup key.')
  })

  it.each([
    [
      '#time',
      { role: 'combobox', name: 'Ask again after' },
    ],
    [
      '#length',
      { role: 'slider', name: 'Length: 20 characters', value: 20 },
    ],
  ])('names %s', async (selector, expected) => {
    expect(await spoken(selector)).toMatchObject(expected)
  })

  it('gives the focus by a click on its label', async () => {
    await page.click('label[for=name]')
    expect(await focused(page)).toBe('name')
  })
})

describe('a secret', () => {
  const eye = 'div:has(> #password) button'

  it('is hidden until the eye is pressed, and says for which field that is', async () => {
    const type = () => page.eval(() => document.querySelector<HTMLInputElement>('#password')!.type)
    expect(await type()).toBe('password')
    expect(await spoken(eye)).toMatchObject({ name: 'Show Password' })
    await focus('#password')
    await page.key('Tab')
    await page.key(' ')
    await expect.poll(type).toBe('text')
    expect(await spoken(eye)).toMatchObject({ name: 'Hide Password' })
    await page.click(eye)
    await expect.poll(type).toBe('password')
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('#password')!.value)).toBe('correct horse')
  })
})

it('loads without losing the focus, and takes no click meanwhile', async () => {
  await page.click('#main')
  await expect.poll(() => text('#main')).toBe('Save (1)')
  await page.click('#loading')
  await focus('#main')
  await page.key('Enter')
  await page.click('#main')
  await settle(page)
  expect(await text('#main')).toBe('Save (1)')
  expect(await focused(page)).toBe('main')
  expect(await spoken('#main')).toMatchObject({ disabled: true })
  await page.click('#loading')
})

it.each([
  [
    'switch',
    '#show',
    'Show all codes',
    'Off: codes stay hidden until you click the eye.',
    'true',
  ],
  [
    'checkbox',
    '#separate',
    'Set up a separate passwords vault next',
    'If codes and passwords share a vault, one password unlocks both.',
    'false',
  ],
])('changes a %s with Space and with a click on its text', async (role, id, name, description, checked) => {
  const other = checked === 'true'
    ? 'false'
    : 'true'
  const selector = `div:is(${id}, :has(> ${id})) [role=${role}]`
  expect(await spoken(selector)).toMatchObject({ role, name, description, checked })
  await focus(selector)
  await page.key(' ')
  await expect.poll(() => spoken(selector)).toMatchObject({ checked: other })
  await page.click(`div:is(${id}, :has(> ${id})) label span:last-child`)
  await expect.poll(() => spoken(selector)).toMatchObject({ checked })
})

describe('radio cards', () => {
  const chosen = (id: string) => page.eval(id => [
    ...document.querySelectorAll(`#${id} [role=radio]`),
  ]
    .map(radio => radio.getAttribute('aria-checked') === 'true'), id)

  it('are one stop for Tab, and arrows choose', async () => {
    expect(await spoken('#kit')).toMatchObject({ role: 'radiogroup', name: 'Recovery kit' })
    expect(await spoken('#kit [role=radio]')).toMatchObject({
      role: 'radio',
      name: 'Normal · recommended',
      description: 'The code opens a copy without your password.',
    })
    await focus('#kit [role=radio]')
    await page.key('ArrowDown')
    await expect.poll(() => chosen('kit')).toEqual([false, true])
    await page.key('Tab')
    expect(await page.eval(() => !!document.activeElement!.closest('#side'))).toBe(true)
    await page.key('Tab', { shift: true })
    expect(await page.eval(() => !!document.activeElement!.closest('#kit'))).toBe(true)
    expect(await chosen('kit')).toEqual([false, true])
  })

  it('are chosen by a click anywhere, but not on a button in them', async () => {
    const clicks = await text('#main')
    await page.click('#reveal')
    await expect.poll(() => text('#main')).not.toBe(clicks)
    expect(await chosen('side')).toEqual([true, false])
    await page.click('#side > div:last-child label')
    await expect.poll(() => chosen('side')).toEqual([false, true])
  })
})

it('moves a slider with the keys', async () => {
  const value = async () => (await spoken('#length')).value
  await focus('#length')
  await page.key('ArrowRight')
  await expect.poll(value).toBe(21)
  await page.key('Home')
  await expect.poll(value).toBe(8)
  await page.key('ArrowLeft')
  await page.key('End')
  await expect.poll(value).toBe(64)
})

it('says how far something is', async () => {
  expect(await spoken('#steps')).toMatchObject({ role: 'progressbar', name: 'Scanned', value: 2 })
  await page.click('#next')
  await expect.poll(() => spoken('#steps')).toMatchObject({ value: 3 })
  await expect.poll(() => spoken('#progress')).toMatchObject({ value: 60 })
})

it('changes tabs with the arrows', async () => {
  const popup = await browser.page(inLook('popup.html'))
  await popup.eval(() => document.querySelector<HTMLElement>('[role=tab]')!.focus())
  await popup.key('ArrowRight')
  await expect.poll(() => popup.eval(() => document.querySelector('[role=tab][aria-selected=true]')!.textContent.trim())).toBe('Passwords')
  expect(await focused(popup)).toContain('passwords')
  await popup.key('End')
  await expect.poll(() => popup.eval(() => document.querySelector('[role=tab][aria-selected=true]')!.textContent.trim())).toBe('Tokens')
})

it('leads from the start page to all others', async () => {
  const pages = readdirSync(path.resolve(import.meta.dirname, '../dev')).filter(file => file.endsWith('.html') && file !== 'index.html')
  const links = () => page.eval(() => document.querySelectorAll<HTMLElement>('nav button').length)
  expect(await links()).toBe(pages.length)
  const found: string[] = []
  for (let i = 1; i <= pages.length; i++) {
    const own = await browser.page(inLook('index.html'))
    await own.click(`nav button:nth-of-type(${i})`)
    await expect.poll(() => own.eval(() => location.pathname).catch(() => '')).not.toBe('/index.html')
    await expect.poll(() => own.eval(() => !!document.querySelector('h1')).catch(() => false)).toBe(true)
    found.push(await own.eval(() => location.pathname.slice(1)))
    await own.close()
  }
  expect(found.toSorted()).toEqual(pages.toSorted())
})
