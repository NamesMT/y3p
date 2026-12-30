import type { Page } from '@local/browser-tests'
import type { Content, Entry, Known, State } from './model'
import type { World } from './world'
import { mkdtempSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { expect } from 'vitest'
import { answer, chooseFile, closed, confirm, DIALOG, exportTo, fill, goToSettings, hasTitle, inVersion, isOwner, nav, press, readKit, rest, setPassword, show, shows, text, unlockWith } from '../daily-help'
import { newVault, stateOf, valuesOf } from './model'
import { MARK } from './world'

// The random user. Every step is done on the screen, as a person does it, and changes the model only when the
// screen has said that it is done. A step that is cut off leaves both states as possible, and the next look at what
// is saved decides which one it is.

const KINDS = {
  code: {
    list: 'Codes',
    add: 'Add a code',
    secret: 'Setup key',
    account: 'Account',
  },
  password: {
    list: 'Passwords',
    add: 'Add a password',
    secret: 'Password',
    account: 'Account',
  },
  token: {
    list: 'Tokens',
    add: 'Add a token',
    secret: 'Token',
    account: 'Used for',
  },
} as const

/** An exported file, and what opens it. */
interface Backup {
  file: string
  state: State
}

/** How a step can be cut off. */
const CUTS = ['kill', 'close', 'lock', 'computer'] as const
type Cut = typeof CUTS[number]

const NO_DATABASE = 'The database doesn’t open'
/** A step met a damage and settled it. The vault can be another one now, so the step ends there. */
export class Settled extends Error {}

export class User {
  #count = 0
  readonly #backups: Backup[] = []
  /** What the last step was, for the report. */
  readonly log: string[] = []
  /** How often each step was done. */
  readonly done = new Map<string, number>()
  readonly cuts = new Map<Cut, number>()
  /** What a look while the browser was closed has found. */
  wrong: string[] = []

  constructor(readonly world: World) {}

  get #dice() {
    return this.world.dice
  }

  get #vaults(): Known[] {
    return this.world.model.vaults
  }

  // Invented values. No two are the same.

  #word(kind: string): string {
    return `${MARK}-${kind}-${++this.#count}-${this.#dice.below(1e9).toString(36)}`
  }

  #secret(kind: Entry['kind']): string {
    if (kind !== 'code')
      return this.#word(kind)
    // 20 bytes in base32
    const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
    return MARK.toUpperCase() + Array.from({ length: 26 }, () => letters[this.#dice.below(32)]).join('')
  }

  #password(): string {
    return `${MARK} five invented words ${++this.#count} ${this.#dice.below(1e9).toString(36)}`
  }

  // Getting somewhere.

  /** A full page that shows this vault, unlocked, with nothing in front of the list. */
  async at(vault: Known, which = this.#dice.below(2)): Promise<Page> {
    const { world } = this
    const address = `vault.html#${vault.number}`
    let page = world.pages[which]
    if (page && !await page.isOpen())
      page = null
    if (!page) {
      page = await world.browser.page(address)
      world.pages[which] = page
      this.log.push(`  opens page ${which}`)
    }
    await page.send('Page.bringToFront')
    const isFree = await page.eval(selector => !!document.querySelector('nav') && !document.querySelector(`${selector}, #entry-name`), DIALOG)
    if (!isFree) {
      // Nothing to go back to: a form, a dialog, or a page in front.
      await page.eval((address) => {
        history.replaceState(null, '', address)
        location.reload()
      }, `/${address}`)
      await sleep(100)
    }
    else {
      // Again if the page wrote its own address in the same moment
      let isThere = false
      await expect.poll(async () => {
        const was = isThere
        isThere = await page.eval((number) => {
          if (new RegExp(`^#${number}(/|$)`).test(location.hash))
            return true
          location.hash = `#${number}`
          return false
        }, vault.number)
        return was && isThere
      }, { message: `the address of vault ${vault.number}` }).toBe(true)
    }
    if (vault.damage) {
      await this.#settle(page, vault)
      await this.#isOpen(page, vault)
      throw new Settled()
    }
    else if (await this.#isLocked(page, vault)) {
      await unlockWith(page, vault.password)
    }
    await this.#isOpen(page, vault)
    // What stands above the list, or beside it, from a step before
    await nav(page, 'Codes')
    return page
  }

  /** Waits until it shows the vault as open. */
  async #isOpen(page: Page, vault: Known): Promise<void> {
    await expect.poll(() => page.eval(() => document.querySelector('h1')?.textContent.trim() ?? ''), { message: `vault ${vault.number} to be open`, timeout: 20_000 }).toBe(`y3p: ${vault.name}`)
    vault.isBehind = false
  }

  /** Waits until it is certain whether this page has it open. */
  async #isLocked(page: Page, vault: Known): Promise<boolean> {
    let locked: boolean | null = null
    await expect.poll(async () => {
      const title = await text(page, 'h1:not(.sr-only)')
      const [open, isList] = await page.eval(() => {
        const buttons = Array.from(document.querySelectorAll<HTMLElement>('nav button'))
        const isList = !!document.querySelector('section[aria-label=Entries]')
        // Out of the settings, the trash and the like
        if (!isList && !document.querySelector('h1:not(.sr-only)'))
          buttons.find(({ textContent }) => /^\s*Codes/.test(textContent))?.click()
        return [buttons.map(({ textContent }) => textContent.trim()).find(text => text.startsWith('Lock ')) ?? '', isList] as const
      })
      if (title.startsWith('Unlock')) {
        // Another page may have opened it, and this one is about to hear of that.
        const isShared = await page.eval(async name => name in await chrome.storage.session.get(name), `open-${vault.number}`)
        locked = (!title.includes('Vault') || title.includes(this.#shown(vault))) && !isShared
          ? true
          : null
      }
      else {
        locked = isList && open === `Lock ${vault.name}`
          ? false
          : null
      }
      return locked
    }, { message: `the state of vault ${vault.number}`, timeout: 20_000 }).not.toBe(null)
    return locked!
  }

  /** Its name while it is locked */
  #shown({ number }: Known): string {
    return `Vault ${String(number).padStart(2, '0')}`
  }

  async #saved(page: Page, name: string): Promise<void> {
    await expect.poll(() => page.eval((name) => {
      const title = document.querySelector('article h2')?.textContent.trim()
      return !document.querySelector('#entry-name') && title === name
    }, name), { message: `"${name}" to be saved`, timeout: 20_000 }).toBe(true)
  }

  /** Says this, and has no such button any more: the text alone can still be that of a step before. */
  async #says(page: Page, said: string, button: string, notInList = ''): Promise<void> {
    await expect.poll(() => page.eval((said, button, notInList) => document.body.textContent.replaceAll(/\s+/g, ' ').includes(said)
      && !Array.from(document.querySelectorAll('button')).some(({ ariaLabel, textContent }) => (ariaLabel ?? textContent).trim() === button)
      && !Array.from(document.querySelectorAll('[role=row] b')).some(({ textContent }) => textContent.trim() === notInList), said, button, notInList), { message: `"${said}"`, timeout: 20_000 }).toBe(true)
  }

  // Being cut off.

  /**
   * Does the last click of a step, and maybe cuts it off. `confirm` waits until the screen says that it is saved.
   * From then on, `after` is what the vault has, also if the cut comes a moment later.
   */
  async #finish(page: Page, vault: Known, after: State, click: () => Promise<unknown>, confirm: () => Promise<unknown>, cut = 0.2): Promise<'done' | 'cut after it' | 'cut'> {
    if (!this.#dice.chance(cut)) {
      await click()
      await confirm()
      this.world.model.set(vault, after)
      return 'done'
    }
    const how = this.#dice.pick(CUTS)
    const wait = this.#dice.below(250)
    this.log.push(`  cut off by "${how}" after ${wait} ms`)
    this.cuts.set(how, (this.cuts.get(how) ?? 0) + 1)
    await click()
    const isSaid = await Promise.race([
      confirm().then(() => true, () => false),
      sleep(wait).then(() => false),
    ])
    if (isSaid) {
      this.log.push('  it was saved before')
      this.world.model.set(vault, after)
    }
    else {
      this.#unsure(vault, after)
    }
    switch (how) {
      case 'kill':
        this.wrong.push(...await this.world.stop('kill'))
        await this.begin()
        break
      case 'close':
        await page.close()
        this.world.pages[this.world.pages.indexOf(page)] = null
        break
      case 'lock':
      case 'computer':
        await this.#tellAll(how === 'lock'
          ? { lock: vault.number }
          : { computer: 'locked' })
    }
    // A worker has up to a second for its last save.
    await sleep(1300)
    return isSaid
      ? 'cut after it'
      : 'cut'
  }

  /** A save was cut off: it can be done, or what was typed can be in an unsaved form. */
  #unsure(vault: Known, after: State): void {
    const before = new Set(valuesOf(vault.content))
    valuesOf(after.content).filter(value => !before.has(value)).forEach(value => vault.typed.add(value))
    vault.maybe = [after]
    vault.isBehind = true
  }

  /** As another page, or the background worker, tells all pages. */
  async #tellAll(message: object): Promise<void> {
    const from = this.world.pages.find(page => page)!
    // In the order of `lockWithComputer` and `lockEverywhere`
    await from.eval(async (message) => {
      const { lock } = message as { lock?: number }
      const channel = new BroadcastChannel('y3p')
      const names = async () => Object.keys(await chrome.storage.session.get(null))
      if (lock === undefined)
        channel.postMessage(message)
      const numbers = lock === undefined
        ? new Set((await names()).flatMap(name => /^(?:open|own)-(\d+)/.exec(name)?.[1] ?? []).map(Number))
        : [lock]
      for (const number of numbers) {
        channel.postMessage({ lock: number })
        // Also of a page that is gone: a popup can end before it takes its time away. There is no key in that.
        await chrome.storage.session.remove((await names()).filter(name => name === `open-${number}` || name.startsWith(`own-${number}-`)))
        channel.postMessage({ lock: number })
      }
      channel.close()
    }, message)
  }

  /** Starts the browser, and opens a page of the app before the tests look at anything. */
  async begin(options = {}): Promise<void> {
    await this.world.start(options)
    if (await this.begin2())
      return
    // The first page says it: y3p makes a new database only after another start.
    this.log.push('  starts the browser again, because the database does not open')
    this.wrong.push(...await this.world.stop('close'))
    await this.world.start(options)
    expect(await this.begin2()).toBe(true)
  }

  /** The same, in a browser that runs already. `false` if that has to start again. */
  async begin2(): Promise<boolean> {
    const page = await this.world.browser.page('vault.html')
    this.world.pages[0] = page
    const isThere = () => expect.poll(() => page.eval(() => !!document.querySelector('nav, h1') && !document.body.textContent.includes('Opening your vaults')), { message: 'the app to start', timeout: 30_000 }).toBe(true)
    await isThere()
    if (await text(page, 'h1:not(.sr-only)') !== NO_DATABASE)
      return true
    if (!(await text(page)).includes('Make a new database'))
      return false
    await press(page, 'Make a new database')
    await expect.poll(() => text(page), { message: 'a new database', timeout: 30_000 }).not.toContain(NO_DATABASE)
    await isThere()
    return true
  }

  // Entries.

  #open(): Known[] {
    return this.#vaults.filter(({ removed }) => !removed)
  }

  #some(inTrash: boolean, from = this.#open()): { vault: Known, entry: Entry } | null {
    const all = from.flatMap(vault => vault.content.filter(entry => entry.inTrash === inTrash).map(entry => ({ vault, entry })))
    return all.length
      ? this.#dice.pick(all)
      : null
  }

  /** A copy of the state with one change of an entry. */
  #with(vault: Known, entry: Entry | null, change: (content: Content, entry: Entry) => void): State {
    const at = entry
      ? vault.content.indexOf(entry)
      : -1
    const state = stateOf(vault)
    change(state.content, state.content[at]!)
    return state
  }

  async add(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    const kind = this.#dice.pick([
      'code',
      'password',
      'password',
      'token',
    ] as const)
    const entry: Entry = {
      kind,
      name: this.#word('name'),
      account: this.#dice.chance(0.5)
        ? this.#word('account')
        : '',
      inTrash: false,
      secrets: [
        this.#secret(kind),
      ],
      notes: [],
    }
    const inPopup = this.#dice.chance(0.3)
    this.log.push(`adds ${entry.name} to vault ${vault.number}${inPopup ? ' in the popup' : ''}`)
    const page = inPopup
      ? await this.#popup(vault)
      : await this.at(vault)
    if (inPopup)
      await press(page, KINDS[kind].list)
    else
      await nav(page, KINDS[kind].list)
    await press(page, KINDS[kind].add)
    await this.#type(page, entry)
    const after = this.#with(vault, null, content => void content.push(entry))
    if (!inPopup) {
      await this.#finish(page, vault, after, () => press(page, 'Save'), () => this.#saved(page, entry.name))
      return 'add'
    }
    // The popup can close at any moment.
    if (this.#dice.chance(0.25)) {
      this.#unsure(vault, after)
      await press(page, 'Save')
      await sleep(this.#dice.below(150))
      await this.#closePopup(page)
      await sleep(500)
      return 'add in the popup, closed'
    }
    await press(page, 'Save')
    await expect.poll(() => page.eval(name => !document.querySelector('#entry-name') && document.body.textContent.includes(name), entry.name), { timeout: 20_000 }).toBe(true)
    this.world.model.set(vault, after)
    await this.#closePopup(page)
    return 'add in the popup'
  }

  async #type(page: Page, { kind, name, account, secrets, notes }: Entry): Promise<void> {
    await fill(page, 'Name', name)
    if (account)
      await fill(page, KINDS[kind].account, account)
    await fill(page, KINDS[kind].secret, secrets[0]!)
    if (notes.length) {
      await press(page, 'Add notes')
      await fill(page, 'Notes', notes[0]!)
    }
  }

  async #popup(vault: Known): Promise<Page> {
    const { world } = this
    // It shows the vault that was used last.
    await this.at(vault)
    await world.front.send('Page.bringToFront')
    const page = world.pages.find(page => page)!
    await page.eval(async number => await chrome.storage.local.set({ last: number }), vault.number)
    await world.browser.click(world.front)
    const popup = await world.browser.popup()
    await expect.poll(() => popup.eval(() => document.querySelector('[role=tab], h1')?.textContent.trim() ?? ''), { timeout: 15_000 }).not.toBe('')
    if ((await text(popup, 'h1')).startsWith('Unlock'))
      await unlockWith(popup, vault.password)
    await expect.poll(() => popup.eval(() => !!document.querySelector('[role=tab]')), { message: 'the popup to be open', timeout: 15_000 }).toBe(true)
    return popup
  }

  async #closePopup(popup: Page): Promise<void> {
    await popup.eval(() => close()).catch(() => {})
    await popup.closed()
  }

  async edit(): Promise<string | null> {
    const found = this.#some(false)
    if (!found)
      return null
    const { vault, entry } = found
    const secret = this.#dice.chance(0.8)
      ? this.#secret(entry.kind)
      : null
    const notes = !secret || this.#dice.chance(0.2)
      ? this.#word('note')
      : null
    const account = this.#dice.chance(0.2)
      ? this.#word('account')
      : null
    this.log.push(`edits ${entry.name} in vault ${vault.number}: ${[secret, notes, account].filter(Boolean).join(', ')}`)
    const page = await this.at(vault)
    await show(page, KINDS[entry.kind].list, entry.name)
    await press(page, 'Edit')
    await this.#change(page, entry, { secret, notes, account })
    const { model } = this.world
    const after = this.#with(vault, entry, (_, entry) => {
      if (secret)
        model.write(entry.secrets, secret)
      if (notes)
        model.write(entry.notes, notes)
      if (account)
        entry.account = account
    })
    await this.#finish(page, vault, after, () => press(page, 'Save'), () => this.#saved(page, entry.name))
    return 'edit'
  }

  async #change(page: Page, { kind }: Entry, { secret, notes, account }: { secret?: string | null, notes?: string | null, account?: string | null }): Promise<void> {
    if (account)
      await fill(page, KINDS[kind].account, account)
    if (secret)
      await fill(page, KINDS[kind].secret, secret)
    if (notes) {
      await press(page, 'Show notes')
      await expect.poll(() => page.eval(() => !!document.getElementById('entry-notes'))).toBe(true)
      await fill(page, 'Notes', notes)
    }
  }

  /** The same entry in both pages: the user picks one of two new values. */
  async editTwice(): Promise<string | null> {
    const found = this.#some(false)
    if (!found)
      return null
    const { vault, entry } = found
    const [mine, theirs] = [
      this.#secret(entry.kind),
      this.#secret(entry.kind),
    ]
    const pick = this.#dice.pick(['mine', 'theirs'] as const)
    this.log.push(`edits ${entry.name} in vault ${vault.number} in both pages: ${mine}, ${theirs}, and picks ${pick}`)
    const { model } = this.world
    const first = await this.at(vault, 0)
    await show(first, KINDS[entry.kind].list, entry.name)
    await press(first, 'Edit')
    await fill(first, KINDS[entry.kind].secret, mine)
    const second = await this.at(vault, 1)
    await show(second, KINDS[entry.kind].list, entry.name)
    await press(second, 'Edit')
    await fill(second, KINDS[entry.kind].secret, theirs)
    await press(second, 'Save')
    await this.#saved(second, entry.name)
    model.set(vault, this.#with(vault, entry, (_, entry) => model.write(entry.secrets, theirs)))
    await first.send('Page.bringToFront')
    await press(first, 'Save')
    await shows(first, 'was also changed elsewhere', DIALOG)
    await first.click(`[role=dialog] [role=radio][value=${pick}]`)
    await answer(first, 'Save')
    await this.#saved(first, entry.name)
    if (pick === 'mine') {
      const now = vault.content.find(({ name }) => name === entry.name)!
      model.set(vault, this.#with(vault, now, (_, entry) => model.write(entry.secrets, mine)))
    }
    return 'edit in two pages'
  }

  /** Two new entries, saved in both pages at the same moment: neither save may undo the other. */
  async saveTogether(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    const entries = [0, 1].map((): Entry => ({
      kind: 'password',
      name: this.#word('name'),
      account: '',
      inTrash: false,
      secrets: [
        this.#secret('password'),
      ],
      notes: [],
    }))
    this.log.push(`adds ${entries.map(({ name }) => name).join(' and ')} to vault ${vault.number} in both pages at once`)
    const pages: Page[] = []
    for (const [i, entry] of entries.entries()) {
      const page = await this.at(vault, i)
      await nav(page, 'Passwords')
      await press(page, 'Add a password')
      await this.#type(page, entry)
      pages.push(page)
    }
    await Promise.all(pages.map(page => page.eval(() => {
      const button = Array.from(document.querySelectorAll('button')).find(({ textContent }) => textContent.trim() === 'Save')
      button!.click()
    })))
    await Promise.all(pages.map((page, i) => this.#saved(page, entries[i]!.name)))
    this.world.model.set(vault, this.#with(vault, null, content => void content.push(...entries)))
    return 'save in two pages at once'
  }

  async trash(): Promise<string | null> {
    const found = this.#some(false)
    if (!found)
      return null
    const { vault, entry } = found
    const undoes = this.#dice.chance(0.2)
    this.log.push(`trashes ${entry.name} of vault ${vault.number}${undoes ? ', and takes it back' : ''}`)
    const page = await this.at(vault)
    await show(page, KINDS[entry.kind].list, entry.name)
    await press(page, 'Edit')
    const after = this.#with(vault, entry, (_, entry) => void (entry.inTrash = true))
    const before = stateOf(vault)
    const result = await this.#finish(page, vault, after, () => press(page, 'Move to trash'), () => this.#says(page, `Moved ${entry.name} to the trash`, 'Move to trash', entry.name))
    if (result === 'done' && undoes) {
      await press(page, 'Undo')
      await this.#saved(page, entry.name)
      this.world.model.set(vault, before)
    }
    return 'trash'
  }

  async restore(): Promise<string | null> {
    const found = this.#some(true)
    if (!found)
      return null
    const { vault, entry } = found
    this.log.push(`restores ${entry.name} of vault ${vault.number}`)
    const page = await this.at(vault)
    await nav(page, 'Trash')
    const after = this.#with(vault, entry, (_, entry) => void (entry.inTrash = false))
    await this.#finish(page, vault, after, () => press(page, `Restore ${entry.name}`), () => this.#says(page, `Restored ${entry.name}`, `Restore ${entry.name}`))
    return 'restore from the trash'
  }

  async erase(): Promise<string | null> {
    const found = this.#some(true)
    if (!found)
      return null
    const { vault, entry } = found
    const alsoCopies = this.#dice.chance(0.5)
    this.log.push(`erases ${entry.name} of vault ${vault.number}${alsoCopies ? ' and all earlier copies' : ''}`)
    const page = await this.at(vault)
    await nav(page, 'Trash')
    await press(page, `Erase ${entry.name}`)
    await shows(page, 'Erase 1 entry permanently?', DIALOG)
    // Those that a damage brought back are not in the model.
    const forms = [...vault.drafts].filter(([, name]) => name === entry.name).map(([value]) => value)
    if (forms.length)
      await expect.poll(async () => Number(/(\d+) unsaved forms? go/.exec(await text(page, DIALOG))?.[1] ?? 0), { message: 'to hear of the unsaved forms' }).toBeGreaterThanOrEqual(forms.length)
    if (alsoCopies)
      await page.click('[role=alertdialog] [role=checkbox]')
    const after = {
      ...this.#with(vault, entry, (content, entry) => void content.splice(content.indexOf(entry), 1)),
      drops: forms,
      dropsCopies: alsoCopies,
    }
    const { model } = this.world
    const gone = [
      entry.name,
      ...valuesOf([entry]),
      ...forms,
    ]
    const result = await this.#finish(page, vault, after, () => answer(page, 'Erase 1 entry'), () => this.#says(page, 'Erased 1 entry', `Erase ${entry.name}`))
    if (result !== 'cut')
      model.forget(vault, gone, alsoCopies)
    return 'erase'
  }

  async clearVersions(): Promise<string | null> {
    const all = this.#open().flatMap(vault => vault.content.filter(({ secrets, inTrash }) => secrets.length > 2 && !inTrash).map(entry => ({ vault, entry })))
    if (!all.length)
      return null
    const { vault, entry } = this.#dice.pick(all)
    const bringsBack = this.#dice.chance(0.6)
    const at = 1 + this.#dice.below(entry.secrets.length - 1)
    this.log.push(bringsBack
      ? `brings version ${at} of ${entry.name} in vault ${vault.number} back`
      : `clears the versions of ${entry.name} in vault ${vault.number}`)
    const page = await this.at(vault)
    await show(page, KINDS[entry.kind].list, entry.name)
    await press(page, 'Earlier versions')
    const versions = () => page.eval(() => document.querySelectorAll('main section[aria-label] li:not(section[aria-label=Notes] li)').length)
    await expect.poll(versions, { timeout: 15_000 }).toBe(entry.secrets.length)
    const { model } = this.world
    if (bringsBack) {
      const value = entry.secrets[at]!
      const after = this.#with(vault, entry, (_, entry) => model.write(entry.secrets, value))
      await inVersion(page, at, 'Bring back')
      await sleep(100)
      if (entry.secrets.length === 11) {
        await shows(page, 'goes for good', DIALOG)
        await answer(page, 'Bring back')
        await closed(page)
      }
      const started = Date.now()
      const left = after.content[vault.content.indexOf(entry)]!.secrets.length
      await expect.poll(versions, { message: 'versions after bringing one back', timeout: 20_000 }).toBe(left)
      this.log.push(`  listed after ${Date.now() - started} ms`)
      // With a full list, the first one can still be the old one here. It then moves down, and hidden is the new one.
      await expect.poll(async () => {
        if (await page.eval(() => document.querySelector('main li button')!.textContent.trim() === 'Show')) {
          await inVersion(page, 0, 'Show')
          await sleep(1000)
        }
        return text(page, 'main li')
      }, { message: 'the version brought back', timeout: 20_000 }).toContain(value)
      model.set(vault, after)
      return 'bring a version back'
    }
    const alsoCopies = this.#dice.chance(0.5)
    await press(page, `Clear earlier versions: ${entry.kind === 'code'
      ? 'Setup key'
      : KINDS[entry.kind].secret}`)
    if (alsoCopies)
      await page.click('[role=alertdialog] [role=checkbox]')
    const cleared = entry.secrets.slice(1).filter(value => value !== entry.secrets[0])
    const after = this.#with(vault, entry, (_, entry) => void entry.secrets.splice(1))
    await this.#finish(page, vault, after, () => answer(page, 'Clear'), async () => {
      await closed(page)
      await expect.poll(versions, { timeout: 15_000 }).toBe(1)
    }, 0).then(() => model.forget(vault, cleared, alsoCopies))
    return 'clear versions'
  }

  async move(): Promise<string | null> {
    const found = this.#some(false)
    if (!found)
      return null
    const { vault, entry } = found
    // The model tells entries in one vault apart by their names.
    const others = this.#open().filter(other => other !== vault && !other.content.some(({ name }) => name === entry.name))
    if (!others.length)
      return null
    const to = this.#dice.pick(others)
    this.log.push(`moves ${entry.name} from vault ${vault.number} to vault ${to.number}`)
    const which = this.#dice.below(2)
    await this.at(to, which)
    const page = await this.at(vault, which)
    await show(page, KINDS[entry.kind].list, entry.name)
    await press(page, 'Move to another vault')
    if (this.#open().length > 2) {
      await page.click('[role=dialog] [role=combobox]')
      await expect.poll(() => page.eval((name) => {
        const found = Array.from(document.querySelectorAll<HTMLElement>('[role=option]')).find(({ textContent }) => textContent.includes(name))
        found?.setAttribute('data-wanted', '')
        return !!found
      }, to.name)).toBe(true)
      await page.click('[data-wanted]')
      await expect.poll(() => page.eval(() => document.querySelector('[role=listbox]') === null)).toBe(true)
    }
    const before = structuredClone(entry)
    const there = this.#with(to, null, content => void content.push(before))
    const here = this.#with(vault, entry, (_, entry) => void (entry.inTrash = true))
    if (this.#dice.chance(0.15)) {
      // First there, then away from here: in between it is in both, and never in none.
      this.log.push('  killed while moving')
      Object.assign(to, {
        maybe: [there],
        isBehind: true,
      })
      Object.assign(vault, {
        maybe: [here],
        isBehind: true,
      })
      await answer(page, 'Move')
      await sleep(this.#dice.below(200))
      this.wrong.push(...await this.world.stop('kill'))
      await this.begin()
      return 'move, killed'
    }
    await answer(page, 'Move')
    await closed(page)
    await shows(page, `Moved ${entry.name} to ${to.name}.`, 'body')
    this.world.model.set(to, there)
    this.world.model.set(vault, here)
    return 'move'
  }

  async import(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    const entry: Entry = {
      kind: 'code',
      name: this.#word('name'),
      account: this.#word('account'),
      inTrash: false,
      secrets: [
        this.#secret('code'),
      ],
      notes: [],
    }
    this.log.push(`imports ${entry.name} into vault ${vault.number}`)
    const page = await this.at(vault)
    await press(page, 'Import')
    await hasTitle(page, 'Where do you import from')
    await press(page, 'QR code or link From a website or any other app')
    await press(page, 'Paste a link')
    await fill(page, 'Setup link', `otpauth://totp/${entry.name}:${entry.account}?secret=${entry.secrets[0]}&issuer=${entry.name}`)
    await press(page, 'Read the link')
    await shows(page, 'This code is not saved yet.')
    // It is in a draft before anybody sees it.
    vault.drafts.set(entry.secrets[0]!, null)
    if (this.#dice.chance(0.25)) {
      this.log.push('  and leaves it')
      await this.#leave(page, vault)
      return 'import, left'
    }
    const after = {
      ...this.#with(vault, null, content => void content.push(entry)),
      drops: [entry.secrets[0]!],
    }
    await this.#finish(page, vault, after, () => press(page, 'Save'), () => this.#saved(page, entry.name))
    return 'import'
  }

  // Forms that are left.

  async leaveForm(): Promise<string | null> {
    const found = this.#some(false)
    if (!found)
      return null
    const { vault, entry } = found
    const isNew = this.#dice.chance(0.4)
    const value = this.#secret(entry.kind)
    this.log.push(`types ${value} into ${isNew
      ? 'a new form'
      : `the form of ${entry.name}`} in vault ${vault.number}`)
    const page = await this.at(vault)
    if (isNew) {
      await nav(page, KINDS[entry.kind].list)
      await press(page, KINDS[entry.kind].add)
      await fill(page, 'Name', this.#word('left'))
    }
    else {
      await show(page, KINDS[entry.kind].list, entry.name)
      await press(page, 'Edit')
    }
    await fill(page, KINDS[entry.kind].secret, value)
    // The form keeps it after half a second.
    await sleep(1000)
    vault.drafts.set(value, isNew ? null : entry.name)
    await this.#leave(page, vault)
    return 'leave a form'
  }

  async #leave(page: Page, vault: Known): Promise<void> {
    const how = this.#dice.pick(CUTS)
    this.log.push(`  left by "${how}"`)
    if (how === 'kill') {
      this.wrong.push(...await this.world.stop('kill'))
      await this.begin()
    }
    else if (how === 'close') {
      await page.close()
      this.world.pages[this.world.pages.indexOf(page)] = null
    }
    else {
      await this.#tellAll(how === 'lock'
        ? { lock: vault.number }
        : { computer: 'locked' })
    }
    await sleep(1300)
  }

  /** Goes on with an unsaved form, and saves or discards it. */
  async goOn(): Promise<string | null> {
    const vaults = this.#open().filter(({ drafts, damage }) => drafts.size && !damage)
    if (!vaults.length)
      return null
    const vault = this.#dice.pick(vaults)
    const saves = this.#dice.chance(0.6)
    this.log.push(`goes on with a form in vault ${vault.number}, and ${saves ? 'saves' : 'discards'} it`)
    const page = await this.at(vault)
    await shows(page, 'Your changes are not saved yet')
    await page.click('main button[aria-label^="Go on with"], section button[aria-label^="Go on with"], button[aria-label^="Go on with"]')
    const read = () => page.eval(() => ({
      name: (document.getElementById('entry-name') as HTMLInputElement | null)?.value ?? '',
      account: (document.getElementById('entry-account') as HTMLInputElement | null)?.value ?? '',
      secret: (document.getElementById('entry-secret') as HTMLInputElement | null)?.value ?? '',
    }))
    await expect.poll(async () => (await read()).secret, { timeout: 15_000 }).not.toBe('')
    const { name, account, secret } = await read()
    const isKnown = vault.drafts.has(secret)
    if (!isKnown && !vault.returned.has(secret) && !vault.typed.has(secret))
      throw new Error(`The form has ${secret}, which nobody typed or which was discarded`)
    const { model } = this.world
    if (!saves) {
      await press(page, 'Cancel')
      await answer(page, 'Discard')
      await closed(page)
      vault.drafts.delete(secret)
      if (!valuesOf(vault.content).includes(secret))
        model.forget(vault, [secret], false)
      return 'discard a form'
    }
    const entry = vault.content.find(entry => entry.name === name)
    const kind = await page.eval(() => document.querySelector('label[for=entry-secret]')!.textContent.trim())
    const isNew = await page.eval(() => !Array.from(document.querySelectorAll('main button')).some(({ textContent }) => textContent.trim() === 'View') && !document.querySelector('label[for=entry-secret]')!.textContent.trim().startsWith('New password'))
    await press(page, 'Save')
    const added: Entry = {
      kind: kind === 'Setup key'
        ? 'code'
        : kind === 'Token'
          ? 'token'
          : 'password',
      name,
      account,
      inTrash: false,
      secrets: [secret],
      notes: [],
    }
    const said = () => text(page, DIALOG)
    const isAnswered = (before = '') => expect.poll(async () => await page.eval(() => !document.querySelector('#entry-name')) || ![before, ''].includes(await said()), { message: 'an answer to Save', timeout: 20_000 }).toBe(true)
    await isAnswered()
    const wasInTrash = (await said()).includes('is in the trash')
    if (wasInTrash) {
      const before = await said()
      await answer(page, 'Restore and save')
      // It can ask about another change after this.
      await isAnswered(before)
    }
    const restored = (entry: Entry) => {
      if (wasInTrash)
        entry.inTrash = false
    }
    if ((await said()).includes('was erased')) {
      await answer(page, 'Save as a new entry')
      await this.#saved(page, name)
      model.set(vault, this.#with(vault, null, content => void content.push(added)))
    }
    else if ((await said()).includes('was also changed elsewhere')) {
      await page.click('[role=dialog] [role=radio][value=mine]')
      await answer(page, 'Save')
      await this.#saved(page, name)
      model.set(vault, this.#with(vault, entry!, (_, entry) => {
        restored(entry)
        model.write(entry.secrets, secret)
      }))
    }
    else {
      await this.#saved(page, name)
      model.set(vault, this.#with(vault, isNew ? null : entry!, (content, entry) => {
        if (!entry)
          return void content.push(added)
        restored(entry)
        model.write(entry.secrets, secret)
      }))
    }
    vault.drafts.delete(secret)
    return 'save an old form'
  }

  // Looking.

  /** What the screen says is what the model knows. */
  async read(): Promise<string | null> {
    const found = this.#some(false)
    if (!found)
      return null
    const { vault, entry } = found
    this.log.push(`looks at ${entry.name} in vault ${vault.number}`)
    const page = await this.at(vault)
    await show(page, KINDS[entry.kind].list, entry.name)
    if (entry.kind !== 'code') {
      await press(page, 'Show')
      await shows(page, entry.secrets[0]!, 'article [data-secret]')
    }
    await press(page, 'Earlier versions')
    await expect.poll(() => page.eval(() => document.querySelectorAll('main section[aria-label] li:not(section[aria-label=Notes] li)').length), { timeout: 15_000 }).toBe(entry.secrets.length)
    const at = this.#dice.below(entry.secrets.length)
    await inVersion(page, at, 'Show')
    await shows(page, entry.secrets[at]!, 'main li')
    await press(page, 'Close')
    return 'look at an entry'
  }

  // Locking.

  async lock(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    const how = this.#dice.pick(['page', 'popup', 'computer'] as const)
    this.log.push(`locks ${how === 'computer'
      ? 'the computer'
      : `vault ${vault.number} in the ${how}`}`)
    if (how === 'popup') {
      const popup = await this.#popup(vault)
      await press(popup, `Lock ${vault.name}`)
      await hasTitle(popup, 'Unlock')
      await this.#closePopup(popup)
    }
    else {
      const page = await this.at(vault)
      if (how === 'page')
        await press(page, `Lock ${vault.name}`)
      else
        await this.#tellAll({ computer: 'locked' })
      await hasTitle(page, 'Unlock')
    }
    await sleep(500)
    const locked = how === 'computer'
      ? this.#open()
      : [vault]
    const names = () => this.world.pages.find(page => page)!.eval(async () => Object.keys(await chrome.storage.session.get(null)))
    const left = (await names()).filter(name => locked.some(({ number }) => new RegExp(`^(open|own)-${number}(-|$)`).test(name)))
    if (left.length) {
      await sleep(3000)
      throw new Error(`Locked, and still there: ${left.join(', ')}. After 3 s: ${(await names()).join(', ')}`)
    }
    return `lock in the ${how}`
  }

  async chooseTime(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    const time = this.#dice.pick(['Every time', '30 minutes', '4 hours'])
    this.log.push(`unlocks vault ${vault.number} with "${time}"`)
    const page = await this.at(vault)
    await press(page, `Lock ${vault.name}`)
    await hasTitle(page, 'Unlock')
    await page.click('main [role=combobox]')
    await press(page, time)
    await unlockWith(page, vault.password)
    await this.#isOpen(page, vault)
    return 'choose a time'
  }

  async unlockWithKit(): Promise<string | null> {
    const vaults = this.#open().filter(({ kit, damage }) => kit && !damage)
    if (!vaults.length)
      return null
    const vault = this.#dice.pick(vaults)
    const { code, isStrict } = vault.kit!
    const next = this.#password()
    this.log.push(`opens vault ${vault.number} with its ${isStrict ? 'strict' : 'normal'} kit${isStrict
      ? ''
      : `, and sets "${next}"`}`)
    const page = await this.at(vault)
    await press(page, `Lock ${vault.name}`)
    await hasTitle(page, 'Unlock')
    await press(page, 'Use a recovery kit code')
    await fill(page, 'Kit code', code)
    await page.key('Enter')
    if (isStrict) {
      await shows(page, 'This is a strict kit.')
      await unlockWith(page, vault.password)
      await this.#isOpen(page, vault)
      return 'unlock with a strict kit'
    }
    await hasTitle(page, 'Set a new master password')
    await setPassword(page, next)
    const result = await this.#finish(page, vault, this.#withPassword(vault, next), () => press(page, 'Set password'), () => hasTitle(page, 'Master password changed'))
    if (result === 'done')
      await press(page, 'Done')
    return 'unlock with a normal kit'
  }

  #withPassword(vault: Known, password: string): State {
    const state = stateOf(vault)
    state.old.push({ password: vault.password })
    if (vault.kit?.isStrict)
      state.old.push({ kit: vault.kit.code, password: vault.password })
    return { ...state, password }
  }

  // Keys.

  async changePassword(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    const next = this.#password()
    this.log.push(`changes the password of vault ${vault.number} to "${next}"`)
    const page = await this.at(vault)
    await goToSettings(page, 'Backup and recovery')
    await press(page, 'Change password')
    await isOwner(page, vault.password)
    await press(page, 'I just want another one')
    await press(page, 'Continue')
    await setPassword(page, next)
    const result = await this.#finish(page, vault, this.#withPassword(vault, next), () => press(page, 'Change password'), () => hasTitle(page, 'Master password changed'), 0.2)
    if (result === 'done') {
      if (!this.world.isStuck || !(await text(page)).includes('may still open'))
        expect(await text(page), 'an older copy').not.toContain('may still open')
      else
        this.world.model.let('a damaged database that Chrome cannot delete')
      expect(await text(page), 'an earlier copy').not.toContain('could not be changed')
      await press(page, 'Done')
    }
    return 'change the password'
  }

  async changeKit(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    const isStrict = this.#dice.chance(0.5)
    const old = vault.kit
    this.log.push(`makes a ${isStrict ? 'strict' : 'normal'} kit for vault ${vault.number}`)
    const page = await this.at(vault)
    await goToSettings(page, 'Backup and recovery')
    if (old) {
      await press(page, 'Make a new kit')
      await isOwner(page, vault.password)
      await press(page, 'I just want another one')
      await press(page, isStrict ? 'Strict' : 'Normal · recommended')
      await press(page, 'Continue')
      await expect.poll(async () => /^(?:Recovery kit|A new kit is not enough)/.test(await text(page, 'h1:not(.sr-only)')), { timeout: 15_000 }).toBe(true)
      // From a normal kit to a strict one
      if ((await text(page, 'h1:not(.sr-only)')).startsWith('A new kit'))
        await press(page, 'Only make a new kit')
    }
    else {
      await press(page, 'Save a recovery kit')
      await isOwner(page, vault.password)
      await hasTitle(page, 'Choose a recovery kit')
      await press(page, isStrict ? 'Strict' : 'Normal · recommended')
      await press(page, 'Show my kit')
    }
    const kit = await readKit(page)
    const state = stateOf(vault)
    // From here on, a normal one opens nothing any more. A strict one holds the secret key of the vault, so it
    // works with the current password for ever.
    if (old && !old.isStrict)
      state.old.push({ kit: old.code })
    this.world.model.set(vault, {
      ...state,
      kit: { id: kit.id, code: kit.code, isStrict },
    })
    await confirm(page, kit)
    await expect.poll(async () => /^(?:New recovery kit saved|Export an|Nothing to back up)/.test(await text(page, 'h1:not(.sr-only)')) || (await text(page, 'body')).includes('Recovery kit saved'), { timeout: 15_000 }).toBe(true)
    await sleep(100)
    if ((await text(page, 'h1:not(.sr-only)')).startsWith('New recovery'))
      await press(page, 'Done')
    return 'make a kit'
  }

  // Backups.

  async export(): Promise<string | null> {
    const vaults = this.#open().filter(({ kit, content }) => kit && content.some(({ inTrash }) => !inTrash))
    if (!vaults.length)
      return null
    const vault = this.#dice.pick(vaults)
    this.log.push(`exports vault ${vault.number}`)
    const page = await this.at(vault)
    await goToSettings(page, 'Import and export')
    await press(page, 'Export encrypted backup')
    await hasTitle(page, 'Export an encrypted backup')
    // Two in the same minute have the same name, and only the dialog of Chrome asks before it replaces one.
    const file = await exportTo(page, mkdtempSync(path.join(this.world.folder, 'export-')))
    // Only the test put it there.
    await page.eval(async () => {
      const folder = await navigator.storage.getDirectory()
      for (const name of await Array.fromAsync(folder.keys())) {
        if (name.endsWith('.y3p'))
          await folder.removeEntry(name)
      }
    })
    await press(page, 'Done')
    this.#backups.push({
      file,
      state: stateOf(vault),
    })
    if (this.#backups.length > 4)
      this.#backups.shift()
    return 'export'
  }

  /** Into a vault that is here, or as a new one if it is not here any more. */
  async restoreBackup(): Promise<string | null> {
    const found = this.#backups.length
      ? this.#dice.pick(this.#backups)
      : null
    if (!found)
      return null
    const { file, state } = found
    // The app asks about a damage first.
    const damaged = this.#open().find(({ name, damage }) => name === state.name && damage)
    if (damaged)
      return await this.at(damaged).then(() => null)
    this.log.push(`restores a backup of "${state.name}"`)
    const any = this.#dice.pick(this.#open())
    const page = await this.at(any)
    await goToSettings(page, 'Manage vaults')
    await chooseBackup(page, file)
    await expect.poll(async () => /already here|“Removed vaults”|^Unlock/.test(await text(page, 'h1:not(.sr-only)')) || (await text(page)).includes('Kit code'), { message: 'to hear what the backup is', timeout: 15_000 }).toBe(true)
    let title = await text(page, 'h1:not(.sr-only)')
    const vault = this.#vaults.find(({ name }) => name === state.name)
    if (vault) {
      if (title.includes('Removed vaults')) {
        await press(page, 'Cancel')
        return 'restore a backup of a removed vault'
      }
      if (title.startsWith('Unlock'))
        await unlockWith(page, vault.password)
      await hasTitle(page, `${vault.name} is already here`)
      await this.#bringBack(page, vault, state.content)
      return 'restore into a vault'
    }
    title = await text(page)
    if (!title.includes('Kit code'))
      throw new Error(`Not the page for a kit: ${title}`)
    await fill(page, 'Kit code', state.kit!.code)
    await page.key('Enter')
    if (state.kit!.isStrict) {
      await shows(page, 'This is a strict kit.')
      await unlockWith(page, state.password)
    }
    await hasTitle(page, `Restore ${state.name} on this device`)
    const next = this.#password()
    if (!state.kit!.isStrict)
      await setPassword(page, next)
    await press(page, 'Restore this vault')
    await expect.poll(() => page.eval(() => document.querySelector('h1')?.textContent.trim()), { timeout: 20_000 }).toBe(`y3p: ${state.name}`)
    const number = Number(await page.eval(() => /^#(\d+)/.exec(location.hash)![1]))
    const restored = newVault(number, state.name, state.kit!.isStrict ? state.password : next)
    this.world.model.set(restored, {
      ...stateOf(state),
      password: restored.password,
      removed: false,
      old: state.kit!.isStrict
        ? []
        : [
            { password: state.password },
          ],
    })
    this.#vaults.push(restored)
    return 'restore a deleted vault'
  }

  /** On the page that compares: brings back all that is offered, or nothing. */
  async #bringBack(page: Page, vault: Known, source: Content, wantsAll = this.#dice.chance(0.6)): Promise<void> {
    const has = (name: string) => page.eval(name => Array.from(document.querySelectorAll('button')).some(({ textContent }) => textContent.trim() === name), name)
    await expect.poll(async () => await has('Done') || await has('Cancel'), { timeout: 15_000 }).toBe(true)
    if (await has('Done')) {
      this.log.push('  nothing to bring back')
      await press(page, 'Done')
      return
    }
    if (!wantsAll) {
      this.log.push('  looks only')
      await press(page, 'Cancel')
      return
    }
    // Every box, and then the other side of every field
    await page.eval(() => document.querySelectorAll<HTMLElement>('main [role=checkbox][aria-checked=false]').forEach(box => box.click()))
    await sleep(200)
    await page.eval(() => document.querySelectorAll<HTMLElement>('main [role=radio][value=there][aria-checked=false]').forEach(card => card.click()))
    await sleep(200)
    const button = await page.eval(() => Array.from(document.querySelectorAll('button')).map(({ textContent }) => textContent.trim()).find(text => /^Save \d+ change/.test(text)))
    const before = structuredClone(vault.content)
    await press(page, button!)
    await expect.poll(async () => (await text(page)).includes('Nothing was brought back') || !await has(button!), { timeout: 20_000 }).toBe(true)
    if ((await text(page)).includes('Nothing was brought back')) {
      this.log.push(`  refused: ${await text(page, '[role=alert]')}`)
      await press(page, 'Cancel')
      return
    }
    // What it is now, the store says. The rule: nothing of before is gone, and nothing is here that was in neither.
    this.world.seen = await this.world.look()
    const now = this.world.seen.find(({ number }) => number === vault.number)?.row?.entries
    if (!now)
      throw new Error('Nothing is there after bringing back')
    const values = new Set(valuesOf(now))
    const known = new Set([
      ...valuesOf(before),
      ...valuesOf(source),
    ])
    for (const entry of before) {
      const after = now.find(({ name }) => name === entry.name)
      for (const field of ['secrets', 'notes'] as const) {
        const versions = after?.[field] ?? []
        const lost = entry[field].filter(value => !versions.includes(value))
        // Only the oldest ones may go, and only for others that are there now.
        const isLimit = versions.length === 11 && lost.join() === entry[field].slice(entry[field].length - lost.length).join()
        if (lost.length && !isLimit)
          throw new Error(`Bringing back lost ${lost.join(', ')} of ${entry.name}`)
        this.world.model.let('an eleventh earlier version', lost.length)
      }
    }
    for (const entry of source) {
      const [first] = entry.secrets
      if (first && !values.has(first))
        throw new Error(`Bringing everything back left out ${first} of ${entry.name}`)
    }
    const strange = [...values].filter(value => !known.has(value))
    if (strange.length)
      throw new Error(`Bringing back made up ${strange.join(', ')}`)
    this.log.push(`  brought back: ${button}`)
    this.world.model.set(vault, {
      ...stateOf(vault),
      content: now.map(({ id, ...entry }) => entry),
    })
  }

  async compareEarlier(): Promise<string> {
    const vault = this.#dice.pick(this.#open())
    this.log.push(`compares vault ${vault.number} with an earlier copy`)
    const page = await this.at(vault)
    await goToSettings(page, 'Backup and recovery')
    await press(page, 'Earlier copies')
    await hasTitle(page, 'Earlier copies')
    // As on the page: by the time of what is in them, which is not the order of the saves after a damage
    const copies = this.world.seen.find(({ number }) => number === vault.number)!.copies.toSorted((a, b) => b.savedAt - a.savedAt)
    const shown = await page.eval(() => document.querySelectorAll('main li').length)
    if (!shown) {
      await press(page, 'Back')
      return 'no earlier copies'
    }
    if (shown !== copies.length)
      throw new Error(`The page shows ${shown} earlier copies, and there are ${copies.length}`)
    const at = this.#dice.below(shown)
    await page.click(`main li:nth-child(${at + 1}) button`)
    await hasTitle(page, 'Compare with an earlier copy')
    await this.#bringBack(page, vault, copies[at]!.entries ?? [], this.#dice.chance(0.4))
    return 'compare with an earlier copy'
  }

  // After a damage.

  async settle(): Promise<string | null> {
    const damaged = this.#open().find(({ damage }) => damage)
    if (!damaged)
      return null
    return await this.at(damaged).then(() => null)
  }

  async #settle(page: Page, vault: Known): Promise<void> {
    const { damage } = vault
    const { model } = this.world
    const label = this.#shown(vault)
    await expect.poll(async () => {
      const title = await text(page, 'h1:not(.sr-only)')
      // Out of the settings and the like
      if (!title)
        await page.eval(() => Array.from(document.querySelectorAll<HTMLElement>('nav button')).find(({ textContent }) => /^\s*Codes/.test(textContent))?.click())
      return title
    }, { message: `the damage of vault ${vault.number}`, timeout: 20_000 }).toMatch(new RegExp(`${label} (?:is missing|went back to an older state)|two states of ${label}|last changes to ${label}`))
    const takes = damage!.row && this.#dice.chance(0.5)
      ? 'database'
      : 'second copy'
    this.log.push(`  finds the damage of vault ${vault.number}: "${await text(page, 'h1:not(.sr-only)')}", and takes the ${takes}`)
    await press(page, `Use the ${takes}`)
    const old = damage!.row
    const newest = stateOf(vault)
    if (takes === 'database') {
      await hasTitle(page, `${label} goes on with the database`)
      vault.damage = null
      model.set(vault, old!)
      // Only in the earlier copy that y3p makes of the other state
      const here = new Set(valuesOf(old!.content))
      valuesOf(newest.content).filter(value => !here.has(value)).forEach(value => vault.aside.add(value))
      const compares = this.#dice.chance(0.7)
      await press(page, compares ? 'Compare them' : 'Not now')
      await unlockWith(page, vault.password)
      if (compares) {
        await hasTitle(page, 'Compare with the other copy')
        await this.#bringBack(page, vault, newest.content)
      }
      return
    }
    await unlockWith(page, vault.password)
    if (old) {
      await hasTitle(page, `${vault.name} goes on with the second copy`)
      vault.damage = null
      if (this.#dice.chance(0.5)) {
        await press(page, 'Compare them')
        await hasTitle(page, 'Compare with the other copy')
        await this.#bringBack(page, vault, old.content)
      }
      else {
        await press(page, 'Not now')
      }
      return
    }
    const title = () => text(page, 'h1:not(.sr-only)')
    if (this.world.isStuck) {
      const isWarned = async () => (await title()).startsWith(`${vault.name} goes on with the second copy`)
      const isOpen = () => page.eval(name => document.querySelector('h1')?.textContent.trim() === `y3p: ${name}`, vault.name)
      await expect.poll(async () => await isWarned() || await isOpen(), { timeout: 20_000 }).toBe(true)
      if (await isWarned()) {
        await shows(page, 'An older copy may still open with an old password or kit')
        this.world.model.let('a damaged database that Chrome cannot delete')
        await press(page, 'Done')
      }
    }
    await this.#isOpen(page, vault)
    vault.damage = null
  }

  // Vaults as a whole.

  async create(): Promise<string | null> {
    if (this.#open().length > 2)
      return null
    const name = this.#word('vault')
    const password = this.#password()
    this.log.push(`makes "${name}" with "${password}"`)
    const page = this.#open().length
      ? await this.at(this.#dice.pick(this.#open()))
      : this.world.pages[0]!
    if (this.#open().length) {
      await goToSettings(page, 'Manage vaults')
      await press(page, 'Create a vault')
      await hasTitle(page, 'New vault')
    }
    else {
      await press(page, 'Create a vault')
    }
    await fill(page, 'Vault name', name)
    await setPassword(page, password)
    await press(page, 'Create vault')
    await hasTitle(page, 'Choose a recovery kit')
    await press(page, 'Skip for now')
    await press(page, 'Skip without saving')
    await this.#known(page, newVault(0, name, password))
    return 'make a vault'
  }

  /** The page shows a new vault now. */
  async #known(page: Page, vault: Known): Promise<void> {
    await expect.poll(() => page.eval(() => document.querySelector('h1')?.textContent.trim()), { message: 'the new vault', timeout: 20_000 }).toBe(`y3p: ${vault.name}`)
    vault.number = Number(await page.eval(() => /^#(\d+)/.exec(location.hash)![1]))
    this.#vaults.push(vault)
  }

  async copyAll(): Promise<string | null> {
    const from = this.#dice.pick(this.#open())
    if (this.#open().length > 2 || !from.content.length)
      return null
    const password = this.#password()
    const withTrash = from.content.some(({ inTrash }) => inTrash) && this.#dice.chance(0.5)
    this.log.push(`copies vault ${from.number} to a new one with "${password}"${withTrash ? ' and its trash' : ''}`)
    const page = await this.at(from)
    await goToSettings(page, 'Backup and recovery')
    await press(page, 'Change password')
    await isOwner(page, from.password)
    await press(page, 'Someone may know it')
    await press(page, 'Continue')
    await press(page, 'Copy everything to a new vault')
    const name = this.#word('copy')
    await fill(page, 'Name of the new vault', name)
    await setPassword(page, password)
    const box = await page.eval(() => document.querySelector('main [role=checkbox]')?.ariaChecked ?? null)
    if (box !== null && (box === 'true') !== withTrash)
      await page.click('main [role=checkbox]')
    await press(page, 'Create and copy')
    await expect.poll(() => text(page, 'h1:not(.sr-only)'), { timeout: 20_000 }).toMatch(/^(?:Everything|Not everything) was copied/)
    await press(page, 'Not now')
    const copy = newVault(0, name, password)
    copy.content = structuredClone(from.content.filter(({ inTrash }) => withTrash || !inTrash))
    // It has other keys, so neither the old password nor the old kit opens it.
    copy.old = [
      { password: from.password },
      ...from.kit
        ? [
            {
              kit: from.kit.code,
              ...from.kit.isStrict && { password: from.password },
            },
          ]
        : [],
    ]
    await this.#known(page, copy)
    return 'copy to a new vault'
  }

  async remove(): Promise<string | null> {
    if (this.#open().length < 2)
      return null
    const vault = this.#dice.pick(this.#open())
    this.log.push(`removes vault ${vault.number}`)
    const page = await this.at(vault)
    await goToSettings(page, 'Manage vaults')
    await press(page, `Remove ${vault.name}`)
    // It locks only when it goes.
    await fill(page, `Type ${vault.name} to confirm`, vault.name)
    await press(page, 'Move to Removed vaults')
    await shows(page, 'still on this device.')
    this.world.model.set(vault, {
      ...stateOf(vault),
      removed: true,
    })
    return 'remove a vault'
  }

  async #toRemoved(): Promise<Page> {
    const page = await this.at(this.#dice.pick(this.#open()))
    await goToSettings(page, 'Manage vaults')
    await press(page, 'Removed vaults')
    await hasTitle(page, 'Removed vaults')
    return page
  }

  async putBack(): Promise<string | null> {
    const removed = this.#vaults.filter(({ removed, damage }) => removed && !damage)
    if (!removed.length || this.#open().length > 2)
      return null
    const vault = this.#dice.pick(removed)
    this.log.push(`puts vault ${vault.number} back`)
    const page = await this.#toRemoved()
    await press(page, `Put back ${this.#shown(vault)}`)
    await hasTitle(page, 'Unlock')
    this.world.model.set(vault, {
      ...stateOf(vault),
      removed: false,
    })
    return 'put a vault back'
  }

  async deleteForGood(): Promise<string | null> {
    const removed = this.#vaults.filter(({ removed, damage }) => removed && !damage)
    if (!removed.length)
      return null
    const vault = this.#dice.pick(removed)
    this.log.push(`deletes vault ${vault.number} for good`)
    const page = await this.#toRemoved()
    await press(page, `Delete for good: ${this.#shown(vault)}`)
    await answer(page, 'Delete for good')
    await shows(page, `${this.#shown(vault)} was deleted`, 'body')
    this.world.forgetVault(vault.number)
    return 'delete a vault for good'
  }

  // The computer.

  async closePage(): Promise<string | null> {
    const open = this.world.pages.flatMap((page, i) => page
      ? [i]
      : [])
    if (open.length < 2)
      return null
    const which = this.#dice.pick(open)
    this.log.push(`closes page ${which}`)
    await this.world.pages[which]!.close()
    this.world.pages[which] = null
    return 'close a page'
  }

  async restart(): Promise<string> {
    const { world } = this
    const how = this.#dice.pick(['close', 'kill'] as const)
    const place = await world.place()
    // The files of a storage bucket are in another folder.
    const canHurt = world.isWhole && place.type === 'default' && this.#vaults.every(({ removed }) => !removed)
    // `isWhole` is about the last look, so nothing may have been cut off since then.
    const damage = canHurt && this.#dice.chance(0.6)
      ? this.#dice.pick([
          'lose the database',
          'lose the second copies',
          ...world.canGoBack
            ? ['go back', 'go back', 'go back']
            : [],
          ...this.#dice.chance(0.4)
            ? ['spoil the database']
            : [],
        ])
      : null
    this.log.push(`${how}s the browser${damage
      ? `, and lets Chrome ${damage}`
      : ''}`)
    this.wrong.push(...await world.stop(how))
    switch (damage) {
      case 'lose the database':
        world.loseDatabase()
        break
      case 'lose the second copies':
        world.loseSecondCopies()
        break
      case 'spoil the database':
        world.spoilDatabase()
        break
      case 'go back':
        this.log.push(`  to ${world.goBack()}`)
        break
    }
    if (!damage && canHurt && how === 'close')
      world.remember()
    await this.begin()
    // Chrome 157 can also empty a database of the older kind that it cannot open. Then the app finds nothing.
    if (damage === 'spoil the database' && (await world.place()).name === place.name)
      this.#vaults.forEach(vault => vault.damage = { row: null })
    return damage ?? `${how} the browser`
  }

  async loseRow(): Promise<string | null> {
    const { world } = this
    if (!world.isWhole)
      return null
    const vault = this.#dice.pick(this.#open())
    const how = this.#dice.pick(['loseRow', 'spoilRow'] as const)
    this.log.push(`lets Chrome ${how === 'loseRow'
      ? 'lose'
      : 'damage'} the record of vault ${vault.number}`)
    await world.closePages()
    await world.loseRow(vault, how)
    await this.begin2()
    return how === 'loseRow'
      ? 'lose a record'
      : 'damage a record'
  }

  /** On a disk of its own, which gets full: nothing is saved, nothing is lost, and then everything goes on. */
  async fullDisk(): Promise<string> {
    const { world } = this
    this.log.push('fills the disk')
    this.wrong.push(...await world.stop('close'))
    await this.begin({ disk: 300 })
    const vault = this.#dice.pick(this.#open())
    const page = await this.at(vault)
    const name = this.#word('full')
    await nav(page, 'Passwords')
    await press(page, 'Add a password')
    await fill(page, 'Name', name)
    await fill(page, 'Password', this.#word('password'))
    const secret = await page.eval(() => (document.getElementById('entry-secret') as HTMLInputElement).value)
    world.browser.fillDisk(this.#dice.pick([0, 100, 600]))
    world.isFull = true
    // The form may hear first that it cannot be kept, and its button moves.
    await rest(page)
    await press(page, 'Save')
    await expect.poll(() => text(page, 'body'), { message: 'to hear of the full disk', timeout: 30_000 }).toMatch(/No space|not saved/i)
    if (await page.eval(name => document.querySelector('article h2')?.textContent.trim() === name, name))
      throw new Error('It says that it was saved, on a full disk')
    this.wrong.push(...await world.check())
    world.browser.fillDisk(250_000)
    world.isFull = false
    const after = this.#with(vault, null, content => void content.push({
      kind: 'password',
      name,
      account: '',
      inTrash: false,
      secrets: [secret],
      notes: [],
    }))
    if (await page.eval(() => !!document.querySelector('#entry-name'))) {
      await press(page, 'Save')
      await this.#saved(page, name)
      world.model.set(vault, after)
    }
    else {
      // The page was replaced by one about the disk. The form may be in a draft.
      this.#unsure(vault, after)
    }
    this.wrong.push(...await world.check())
    this.wrong.push(...await world.stop('close'))
    await this.begin()
    return 'fill the disk'
  }
}

/** Opens the page for a backup, and gives it the file. */
async function chooseBackup(page: Page, file: string): Promise<void> {
  readFileSync(file)
  await press(page, 'Restore a backup')
  await chooseFile(page, file)
}
