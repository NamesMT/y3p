import type { Browser, Context, Page } from '@local/browser-tests'
import type { SeenVault } from '../page/long'
import type { Dice } from './dice'
import type { Credential, Known, State } from './model'
import { Buffer } from 'node:buffer'
import { spawn } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { launch, takeViolations } from '@local/browser-tests'
import { expect, vi } from 'vitest'
import { removeFrom } from '../daily-help'
import { KINDS } from '../store-help'
import { Model, stateOf, valuesOf } from './model'

// The computer of the random user: its profile, its browser, two full pages, and a page of the tests that looks at
// what is saved. And everything that can go wrong with it.

/** In every name, secret and note, also as part of a setup key, and in every password. So one search finds them all. */
export const MARK = 'zq7xk5'

export const hasMark = (text: string): boolean => text.toLowerCase().includes(MARK)

/** The files of the database at an earlier time, and what was known then. */
interface Snapshot {
  folder: string
  vaults: { number: number, saveId: string, state: State, seen: SeenVault, drafts: string[] }[]
}

const place = { type: 'default', name: 'y3p' }

export class World {
  browser!: Browser
  /** The two full pages. `null`: closed. */
  readonly pages: (Page | null)[] = [null, null]
  readonly model = new Model()
  readonly profile = mkdtempSync(path.join(tmpdir(), 'y3p-long-'))
  /** For exported files. */
  readonly folder = mkdtempSync(path.join(tmpdir(), 'y3p-long-files-'))
  /** What was found at the last look. */
  seen: SeenVault[] = []
  #front!: Page
  #probe: Page | null = null
  #worker!: Context
  readonly #keys: Record<number, string> = {}
  readonly #snapshots: Snapshot[] = []
  #lastSnapshot = 0
  /** For each vault and old credential, the files that it was tried on. */
  readonly #tried = new Map<string, string[]>()
  /** While the disk is full, nothing can be read behind the back of the app. */
  isFull = false
  #isSmall = false
  /** How many bytes of the disk were searched. */
  searched = 0
  replaced = 0

  /** An old database can still be there, and the app says so. */
  get isStuck(): boolean {
    return this.kind === 'SQLite' && this.replaced > 0
  }

  constructor(readonly dice: Dice, readonly chrome: '157' | 'current', readonly kind: keyof typeof KINDS) {}

  async start({ disk = 0 } = {}): Promise<void> {
    this.browser = await launch({
      extension: 'test',
      chrome: this.chrome,
      profile: this.profile,
      args: KINDS[this.kind],
      disk,
    })
    this.#isSmall = disk > 0
    // For clicks on the toolbar button, and so that the browser never runs out of pages.
    this.#front = await this.browser.page('about:blank')
  }

  /** Not before the pages of the app had their chance: this page would make an empty database. */
  async #openProbe(): Promise<Context> {
    if (this.#probe && this.#worker && await this.#probe.isOpen().catch(() => false))
      return this.#worker
    const page = await this.browser.page('test.html')
    this.#probe = page
    await vi.waitFor(async () => expect(await page.eval(() => 'modules' in globalThis)).toBe(true), 10_000)
    await page.eval(() => void modules.startTestWorker())
    this.#worker = await page.worker('tests')
    await vi.waitFor(async () => expect(await this.#worker.eval(() => 'workerModules' in globalThis)).toBe(true), 10_000)
    return this.#worker
  }

  /** The tab in which a popup opens. */
  get front(): Page {
    return this.#front
  }

  async place(): Promise<typeof place> {
    await this.#openProbe()
    return await this.#probe!.eval(async () => (await chrome.storage.local.get<Record<string, any>>('place')).place) ?? place
  }

  /** Reads everything that is saved, and opens it with the keys of the model. */
  async look(): Promise<SeenVault[]> {
    const worker = await this.#openProbe()
    const at = await this.place()
    for (const { number, password, maybe } of this.model.vaults) {
      for (const typed of [
        password,
        ...maybe.map(({ password }) => password),
      ])
        this.#keys[number] ??= await worker.eval((at, number, typed) => workerModules.long.keyOf(at as any, number, typed), at, number, typed) ?? undefined!
    }
    return await worker.eval((at, keys) => workerModules.long.look(at as any, keys), at, this.#keys)
  }

  /** Which of these opens the vault as it is saved now. */
  async opens(vault: Known, typed: Credential): Promise<boolean> {
    const worker = await this.#openProbe()
    const at = await this.place()
    const { opens } = await worker.eval((at, number, typed) => workerModules.long.opening(at as any, number, typed, []), at, vault.number, typed)
    const row = this.seen.find(({ number }) => number === vault.number)?.row
    return !!row && opens.includes(row.hash)
  }

  /** Everything that must be true after a step. Gives what is not. */
  async check(): Promise<string[]> {
    if (this.isFull)
      return await this.#checkPages()
    this.seen = await this.look()
    const { model } = this
    const undecided: string[] = []
    // Which password it has, if that was being changed
    for (const vault of model.vaults) {
      const states = [
        stateOf(vault),
        ...vault.maybe,
      ]
      if (new Set(states.map(({ password }) => password)).size < 2)
        continue
      // Never the kit: a normal one opens it with the old password and with the new one.
      const opening: State[] = []
      for (const state of states) {
        if (await this.opens(vault, { password: state.password }))
          opening.push(state)
      }
      if (opening.length === 1)
        model.set(vault, opening[0]!)
      else
        undecided.push(`Vault ${vault.number} opens with ${opening.length} of the passwords before and after a change that was cut off`)
    }
    const wrong = [
      ...undecided,
      ...model.check(this.seen),
    ]
    wrong.push(...await this.#checkOld())
    wrong.push(...await this.#checkPages())
    wrong.push(...(await takeViolations()).map(violation => `A page said: ${violation}`))
    return wrong
  }

  /** Nothing opens with a password or kit that was replaced. Each file is tried once with each of them. */
  async #checkOld(): Promise<string[]> {
    const wrong: string[] = []
    const at = await this.place()
    for (const vault of this.model.vaults) {
      // The database went back to the old password, and nobody has chosen yet.
      if (vault.damage)
        continue
      for (const old of vault.old) {
        const name = `${vault.number} ${JSON.stringify(old)}`
        const { opens, tried } = await this.#worker.eval((at, number, old, known) => workerModules.long.opening(at as any, number, old, known), at, vault.number, old, this.#tried.get(name) ?? [])
        this.#tried.set(name, tried)
        if (opens.length)
          wrong.push(`Vault ${vault.number} still opens with an old ${Object.keys(old).join(' and ')}: ${opens.length} files`)
      }
    }
    return wrong
  }

  /** `chrome.storage`, addresses, and pages of a locked vault. */
  async #checkPages(): Promise<string[]> {
    const wrong: string[] = []
    if (!this.isFull) {
      const stored = await this.#probe!.eval(async () => {
        const plain = (value: unknown): string => value instanceof ArrayBuffer || value instanceof Uint8Array
          ? new TextDecoder('latin1').decode(value as Uint8Array)
          : typeof value === 'object' && value
            ? Object.entries(value).map(([key, value]) => `${key}:${plain(value)}`).join('\n')
            : String(value)
        const areas = await Promise.all((['local', 'session', 'sync', 'managed'] as const).map(area => chrome.storage[area].get(null).catch(() => ({}))))
        return areas.map(plain)
      })
      stored.forEach((text, i) => {
        if (hasMark(text) || this.#hasKit(text))
          wrong.push(`chrome.storage.${['local', 'session', 'sync', 'managed'][i]} has a secret`)
      })
    }
    const { targetInfos } = await this.browser.send('Target.getTargets')
    for (const { url, title } of targetInfos) {
      if (hasMark(`${decodeURIComponent(url)} ${title}`) || this.#hasKit(url))
        wrong.push(`An address or a title has a secret: ${url} ${title}`)
    }
    for (const [i, page] of this.pages.entries()) {
      if (page)
        wrong.push(...(await this.checkPage(page)).map(problem => `Page ${i}: ${problem}`))
    }
    return wrong
  }

  #hasKit(text: string): boolean {
    return this.model.vaults.some(({ kit }) => kit && text.toUpperCase().includes(kit.code.slice(0, 11)))
  }

  /** What a page has of vaults that are locked. */
  async checkPage(page: Page): Promise<string[]> {
    const { html, open, says } = await page.eval(async () => ({
      says: document.querySelector('nav')?.parentElement?.textContent.replaceAll(/\s+/g, ' ') ?? '',
      html: document.documentElement.outerHTML + Array.from(document.querySelectorAll('input, textarea'), input => (input as HTMLInputElement).value).join('\n'),
      open: Object.keys(await chrome.storage.session.get(null)),
    }))
    // A time without a key can be that of a popup that is gone, so the page has the last word.
    const isOpen = (number: number) => open.some(name => new RegExp(`^(open|own)-${number}(-|$)`).test(name))
      && !says.includes(`Vault ${String(number).padStart(2, '0')} locked`)
    const words = (vault: Known) => [
      vault.name,
      ...vault.content.map(({ name }) => name),
      ...valuesOf(vault.content),
      ...vault.drafts.keys(),
      ...vault.typed,
    ]
    // An open one may still name what was just erased from it.
    const allowed = new Set(this.model.vaults.filter(({ number }) => isOpen(number)).flatMap(vault => [
      ...words(vault),
      ...vault.gone.keys(),
    ]))
    return this.model.vaults
      .filter(({ number }) => !isOpen(number))
      .flatMap(vault => words(vault)
        .filter(word => !allowed.has(word) && new RegExp(`${word.replaceAll(/[^\w ]/g, '\\$&')}(?!\\w)`).test(html))
        .map(word => `shows ${word} of vault ${vault.number}, which is locked`))
  }

  // The browser.

  /** Closes or kills it, and searches its files. Then the pages are gone. */
  async stop(how: 'close' | 'kill'): Promise<string[]> {
    const wrong = how === 'close'
      ? (await takeViolations()).map(violation => `A page said: ${violation}`)
      : []
    // A small disk is gone with the browser, so somebody else has to hold it until its files are copied.
    const holder = this.#isSmall
      ? spawn('nsenter', [
          '-t',
          /^\/proc\/(\d+)/.exec(this.browser.profile)![1]!,
          '-U',
          '--preserve-credentials',
          '-m',
          'sleep',
          '600',
        ], { stdio: 'ignore' })
      : null
    if (holder)
      await vi.waitFor(() => expect(existsSync(`/proc/${holder.pid}/root${this.profile}/Default`)).toBe(true), 5000)
    await this.browser[how]()
    this.pages.fill(null)
    this.#probe = null
    if (holder) {
      rmSync(path.join(this.profile, 'Default'), { recursive: true, force: true })
      cpSync(`/proc/${holder.pid}/root${this.profile}/Default`, path.join(this.profile, 'Default'), { recursive: true })
      holder.kill()
    }
    // Violations of a browser that was killed say nothing.
    await takeViolations()
    this.isFull = false
    return [
      ...wrong,
      ...this.#search(),
    ]
  }

  /** No name, secret or password is anywhere in the profile without encryption. */
  #search(): string[] {
    const wrong: string[] = []
    const marks = [
      MARK,
      MARK.toUpperCase(),
    ].flatMap(mark => [
      Buffer.from(mark),
      Buffer.from(mark, 'utf16le'),
    ])
    for (const file of readdirSync(this.profile, { recursive: true, withFileTypes: true })) {
      if (!file.isFile())
        continue
      const name = path.join(file.parentPath, file.name)
      const bytes = readFileSync(name)
      this.searched += bytes.length
      if (marks.some(mark => bytes.includes(mark)))
        wrong.push(`A file on the disk has a name or secret: ${path.relative(this.profile, name)}`)
    }
    return wrong
  }

  // Damage. While no browser runs, and only to one of the two places: both at once is beyond what y3p promises.

  /** Whether both places have the last save of every vault. */
  get isWhole(): boolean {
    return !this.isFull && this.model.vaults.every(vault => !vault.damage && !vault.isBehind && !vault.maybe.length)
  }

  get #databases(): string {
    return path.join(this.profile, 'Default/IndexedDB')
  }

  /** So that the database can go back to this later. */
  remember(): void {
    const folder = path.join(this.folder, `snapshot-${++this.#lastSnapshot}`)
    cpSync(this.#databases, folder, { recursive: true })
    this.#snapshots.push({
      folder,
      vaults: this.model.vaults.flatMap((vault) => {
        const seen = this.seen.find(({ number }) => number === vault.number)
        return seen?.row
          ? [
              {
                number: vault.number,
                saveId: seen.row.save.id,
                state: stateOf(vault),
                seen,
                drafts: [
                  ...vault.drafts.keys(),
                  ...vault.typed,
                  ...vault.returned,
                ],
              },
            ]
          : []
      }),
    })
    if (this.#snapshots.length > 3)
      rmSync(this.#snapshots.shift()!.folder, { recursive: true })
  }

  get canGoBack(): boolean {
    return this.#snapshots.length > 0
  }

  goBack(): string {
    const snapshot = this.dice.pick(this.#snapshots)
    rmSync(this.#databases, { recursive: true })
    cpSync(snapshot.folder, this.#databases, { recursive: true })
    for (const vault of this.model.vaults) {
      const then = snapshot.vaults.find(({ number }) => number === vault.number)
      const now = this.seen.find(({ number }) => number === vault.number)
      const files = then
        ? [then.seen.row, ...then.seen.copies]
        : []
      const texts = new Set(files.flatMap(file => file?.entries?.flatMap(({ name, secrets, notes }) => [
        name,
        ...secrets,
        ...notes,
      ]) ?? []))
      const drafts = then?.seen.drafts.join('\n') ?? ''
      this.model.loseDatabase(vault, {
        drafts: new Set([
          ...vault.drafts.keys(),
        ].filter(draft => drafts.includes(draft))),
        copies: new Set(then?.seen.copies.flatMap(({ entries }) => entries
          ? valuesOf(entries)
          : [])),
      })
      // Those that were saved or discarded since then are unsaved forms again.
      for (const value of then?.drafts ?? []) {
        if (drafts.includes(value) && !vault.drafts.has(value))
          vault.returned.add(value)
      }
      for (const value of vault.gone.keys()) {
        if (texts.has(value) || drafts.includes(value))
          vault.returned.add(value)
      }
      if (then?.saveId !== now?.row?.save.id)
        vault.damage = { row: then?.state ?? null }
    }
    for (const { number } of snapshot.vaults) {
      if (this.model.deleted.has(number))
        this.model.deleted.set(number, true)
    }
    return path.basename(snapshot.folder)
  }

  loseDatabase(): void {
    removeFrom(this.profile, 'IndexedDB')
    this.model.vaults.forEach((vault) => {
      vault.damage = { row: null }
      this.model.loseDatabase(vault, {
        drafts: new Set(),
        copies: new Set(),
      })
    })
  }

  /** The first bytes of every file, as in a test of the store. The app makes a new database in the second start after that. */
  spoilDatabase(): void {
    for (const file of readdirSync(this.#databases, { recursive: true, withFileTypes: true })) {
      if (!file.isFile())
        continue
      const name = path.join(file.parentPath, file.name)
      const bytes = readFileSync(name)
      writeFileSync(name, bytes.fill(0xA5, 0, Math.min(100, bytes.length)))
    }
    this.replaced++
    this.#snapshots.splice(0).forEach(({ folder }) => rmSync(folder, { recursive: true }))
    this.model.vaults.forEach(vault => this.model.loseDatabase(vault, {
      drafts: new Set(),
      copies: new Set(),
    }))
  }

  loseSecondCopies(): void {
    removeFrom(this.profile, 'File System')
    this.model.vaults.forEach(vault => vault.isBehind = true)
  }

  /** One record, while the browser runs and no page of the app is open. */
  async loseRow(vault: Known, how: 'loseRow' | 'spoilRow'): Promise<void> {
    const worker = await this.#openProbe()
    await worker.eval((at, number, how) => workerModules.long[how](at as any, number), await this.place(), vault.number, how)
    vault.damage = { row: null }
  }

  async closePages(): Promise<void> {
    for (const [i, page] of this.pages.entries()) {
      await page?.close()
      this.pages[i] = null
    }
    // A worker that was ended can still have a transaction.
    await sleep(300)
  }

  forgetVault(number: number): void {
    this.model.vaults = this.model.vaults.filter(vault => vault.number !== number)
    this.model.deleted.set(number, false)
    delete this.#keys[number]
  }

  async end(): Promise<void> {
    await this.browser?.kill().catch(() => {})
    await takeViolations()
    mkdirSync(this.folder, { recursive: true })
    for (const folder of [this.profile, this.folder])
      rmSync(folder, { recursive: true, force: true, maxRetries: 5 })
  }
}
