import type { Browser, Page } from '@local/browser-tests'
import type { Code } from './codes'
import { rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { expect } from 'vitest'
import { create, openApp, PASSWORD } from './vault-help'

// Uses the real popup and the real full page as a person does: by what stands on them.

/** What a user sees now, in one line. Without what is only spoken, which stays for some seconds. */
export function text(page: Page, selector = '#app > :not([aria-live])'): Promise<string> {
  return page.eval(selector => Array.from(document.querySelectorAll<HTMLElement>(selector))
    // eslint-disable-next-line unicorn/prefer-dom-node-text-content -- `textContent` also has what is hidden
    .map(place => place.innerText.replaceAll(/\s+/g, ' ').trim())
    .join(' '), selector)
}
export async function shows(page: Page, part: string, selector?: string): Promise<void> {
  await expect.poll(() => text(page, selector), { timeout: 15_000 }).toContain(part)
}
/** A title, or the start of it. */
export async function hasTitle(page: Page, title: string): Promise<void> {
  await expect.poll(() => text(page, 'h1:not(.sr-only)'), { timeout: 15_000 }).toMatch(new RegExp(`^${title}`))
}

/** Clicks on a button, or another control with this name, once it stands still: a page that is loading can draw it anew. */
export async function press(page: Page, name: string): Promise<void> {
  await expect.poll(() => page.eval((name) => {
    const before = document.querySelector('[data-pressed]')
    before?.removeAttribute('data-pressed')
    const found = Array.from(document.querySelectorAll<HTMLElement>('button, [role=option], [role=menuitemradio], [role=radio], [role=checkbox]')).find((element) => {
      const labels = element.getAttribute('aria-labelledby')?.split(' ').map(id => document.getElementById(id)?.textContent)
      const text = element.role === 'option'
        ? element.textContent
        : labels?.join(' ') ?? element.ariaLabel ?? element.textContent
      // Parts of it stand apart only on the screen.
      return element.checkVisibility() && text.replaceAll(/\s+/g, '') === name.replaceAll(' ', '')
    })
    found?.setAttribute('data-pressed', '')
    return !!found && found === before
  }, name), { message: `a button "${name}"`, timeout: 15_000 }).toBe(true)
  await page.click('[data-pressed]')
}

/** Types into the field with this label, in place of what is there. */
export async function fill(page: Page, label: string, value: string): Promise<void> {
  await expect.poll(() => page.eval((label) => {
    const input = Array.from(document.querySelectorAll('label')).find(({ textContent }) => textContent.trim() === label)?.control as HTMLInputElement | null
    input?.focus()
    input?.select()
    return !!input && document.activeElement === input
  }, label), { message: `a field "${label}"`, timeout: 15_000 }).toBe(true)
  await page.type(value)
}

export async function openPopup(browser: Browser, front: Page): Promise<Page> {
  await browser.click(front)
  return await browser.popup()
}
export async function closePopup(popup: Page): Promise<void> {
  await popup.eval(() => close())
  await popup.closed()
}

export async function unlockWith(page: Page, password: string): Promise<void> {
  await fill(page, 'Master password', password)
  await page.key('Enter')
}

/** Locks the last open vault of a full page, which then loads again: nothing is left of what a test put into it. */
export async function lockLast(page: Page, name: string): Promise<void> {
  await page.eval(() => void Object.assign(globalThis, { planted: true }))
  await press(page, `Lock ${name}`)
  await expect.poll(() => page.eval(() => document.readyState === 'complete' && !('planted' in globalThis)), { timeout: 15_000 }).toBe(true)
}

/** The place of a page: what stands after `#`. */
export const placeOf = (page: Page): Promise<string> => page.eval(() => location.hash)

/** Makes a profile with vaults, and closes its browser. What `more` gives is JSON. */
export async function prepare<T>(profile: string, names: string[], more?: (page: Page) => Promise<T>, chrome: '157' | 'current' = 'current'): Promise<T | undefined> {
  const browser = await launch({ extension: 'test', chrome, profile })
  try {
    const page = await openApp(browser)
    for (const name of names)
      await create(page, name)
    return await more?.(page)
  }
  finally {
    await browser.close()
  }
}

/** While its browser is closed. */
export function removeFrom(profile: string, folder: 'IndexedDB' | 'File System'): void {
  rmSync(path.join(profile, 'Default', folder), { recursive: true })
}

/** Opens the menu of files with a click, and gives it a file. */
export async function chooseFile(page: Page, file: string, button = 'Choose a file'): Promise<void> {
  await page.send('Page.enable')
  await page.send('Page.setInterceptFileChooserDialog', { enabled: true })
  await press(page, button)
  const { root } = await page.send('DOM.getDocument')
  const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector: 'input[type=file]' })
  await page.send('DOM.setFileInputFiles', {
    nodeId,
    files: [file],
  })
}

/** Exports with the page, and gives the path of the file. */
export async function exportTo(page: Page, folder: string, button = 'Export encrypted backup'): Promise<string> {
  await page.eval(async () => {
    // Only the new one is to be there.
    const folder = await navigator.storage.getDirectory()
    for (const name of await Array.fromAsync(folder.keys())) {
      if (name.endsWith('.y3p'))
        await folder.removeEntry(name)
    }
    window.showSaveFilePicker = async ({ suggestedName }) =>
      await (await navigator.storage.getDirectory()).getFileHandle(suggestedName, { create: true })
  })
  await press(page, button)
  await hasTitle(page, 'Backup saved')
  const { name, bytes } = await page.eval(async () => {
    const folder = await navigator.storage.getDirectory()
    for await (const name of folder.keys()) {
      if (name.endsWith('.y3p')) {
        const file = await (await folder.getFileHandle(name)).getFile()
        return {
          name,
          bytes: new Uint8Array(await file.arrayBuffer()).toBase64(),
        }
      }
    }
    throw new Error('No file')
  })
  const file = path.join(folder, name)
  writeFileSync(file, Uint8Array.fromBase64(bytes))
  return file
}

// The left column, entries and dialogs.

/** An open dialog */
export const DIALOG = '[role=alertdialog], [role=dialog]'
export const closed = (page: Page) => expect.poll(() => page.eval(selector => !document.querySelector(selector), DIALOG), { timeout: 15_000 }).toBe(true)
/** Answers the question for the master password. */
export async function give(page: Page, password = PASSWORD): Promise<void> {
  await expect.poll(() => page.eval(selector => !!document.activeElement?.closest(selector), DIALOG), { timeout: 15_000 }).toBe(true)
  await page.eval(() => {
    const input = document.querySelector<HTMLInputElement>('[role=dialog] input')!
    input.focus()
    input.select()
  })
  await page.type(password)
  await page.key('Enter')
}

/** The button with this text in the open dialog. The page behind it can have one too. */
export async function answer(page: Page, name: string): Promise<void> {
  await expect.poll(() => page.eval((selector, name) => {
    const found = Array.from(document.querySelectorAll<HTMLButtonElement>(selector)).flatMap(dialog => [
      ...dialog.querySelectorAll('button'),
    ]).find(button => button.textContent.trim() === name && !button.disabled)
    found?.click()
    return !!found
  }, DIALOG, name), { message: name, timeout: 15_000 }).toBe(true)
}
/** Goes there with the left column. */
export async function nav(page: Page, name: string): Promise<void> {
  await expect.poll(() => page.eval((name) => {
    const found = Array.from(document.querySelectorAll<HTMLElement>('nav button')).find(({ textContent }) => textContent.trim().startsWith(name))
    found?.click()
    return !!found
  }, name), { message: name, timeout: 15_000 }).toBe(true)
}
/** Opens an entry of the list. */
export async function show(page: Page, kind: 'Codes' | 'Passwords' | 'Tokens', name: string): Promise<void> {
  await nav(page, kind)
  await expect.poll(() => page.eval((name) => {
    const found = Array.from(document.querySelectorAll('[role=row]')).find(row => row.querySelector('b bdi')?.textContent.trim() === name)
    found?.querySelector('button')!.click()
    return !!found
  }, name), { message: name, timeout: 15_000 }).toBe(true)
  await shows(page, name, 'article')
}
/** Clicks on a button in the row of a version, counted from 0. */
export function inVersion(page: Page, at: number, button: string) {
  return expect.poll(() => page.eval((at, button) => {
    const found = Array.from(document.querySelectorAll('main li')[at]?.querySelectorAll('button') ?? []).find(({ textContent }) => textContent.trim() === button)
    found?.click()
    return !!found
  }, at, button), { message: button, timeout: 15_000 }).toBe(true)
}
export const versions = (page: Page) => page.eval(() => document.querySelectorAll('main li').length)
/** Longer than the time until a draft is kept */
export const rest = (page: Page) => page.eval(() => new Promise(resolve => setTimeout(resolve, 900)))

export interface ShownKit {
  id: string
  code: string
  /** As it is drawn on the page */
  drawing: Code
}

/** What a person can copy from the page with a new kit. */
export async function readKit(page: Page): Promise<ShownKit> {
  await hasTitle(page, 'Recovery kit ')
  return await page.eval(() => {
    const id = /Recovery kit (\w{4})/.exec(document.querySelector('h1:not(.sr-only)')!.textContent)![1]!
    const code = Array.from(document.querySelectorAll('main ol li'), group => group.textContent.trim()).join('-')
    const picture = document.querySelector('main svg[role=img]')!
    const size = picture.getAttribute('viewBox')!.split(' ').map(Number)[2]! - 8
    const squares = new Uint8Array(Math.ceil(size * size / 8))
    for (const [, x, y, length] of picture.querySelector('path')!.getAttribute('d')!.matchAll(/M(\d+) (\d+)h(\d+)/g)) {
      for (let i = 0; i < Number(length); i++) {
        const at = (Number(y) - 4) * size + Number(x) - 4 + i
        squares[at >> 3]! |= 128 >> at % 8
      }
    }
    return {
      id,
      code,
      drawing: {
        text: code,
        size,
        squares: squares.toBase64(),
      },
    }
  })
}

/** Copies the group that the page asks for. */
export async function confirm(page: Page, { code }: ShownKit): Promise<void> {
  await press(page, 'I saved it')
  await hasTitle(page, 'Check your saved kit')
  const group = Number(/Group (\d) of 6/.exec(await text(page))![1])
  await fill(page, `Group ${group} of 6`, code.split('-')[group - 1]!.toLowerCase())
  await press(page, 'Confirm')
}

export async function setPassword(page: Page, password: string): Promise<void> {
  await fill(page, 'Master password', password)
  await fill(page, 'Confirm password', password)
}

/** Before a new password or kit, another device or another storage */
export async function isOwner(page: Page, password = PASSWORD): Promise<void> {
  await hasTitle(page, 'Is it you?')
  await fill(page, 'Master password', password)
  await press(page, 'Continue')
}

export async function goToSettings(page: Page, section: string): Promise<void> {
  await press(page, 'Settings')
  await press(page, section)
}
