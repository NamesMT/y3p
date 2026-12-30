import type { Browser, Context, Page } from '@local/browser-tests'
import type { Edit, Saved } from './page/store'
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { afterEach, expect, vi } from 'vitest'

// For the tests of the store. They run in both kinds of database that Chrome has: which one a user has is
// decided by Google's rollout. A vault is a list of names here: see `page/store.ts`.

/** Without a word, Chrome for Testing takes the new kind. */
export const KINDS = {
  SQLite: [],
  LevelDB: ['--disable-features=IdbSqliteOnDiskRollout'],
}
export type Kind = keyof typeof KINDS

/** Everything that a test starts or makes, to be ended after it. */
const cleanups: (() => unknown)[] = []
afterEach(async () => {
  for (const clean of cleanups.splice(0).reverse())
    await clean()
})

export function profileFolder(): string {
  const folder = mkdtempSync(path.join(tmpdir(), 'y3p-store-'))
  cleanups.push(() => rmSync(folder, { recursive: true, force: true, maxRetries: 5 }))
  return folder
}

/**
 * Damages the database while Chrome is closed, so that it does not open. What this gives puts the whole one back,
 * beside the new one that y3p has made since.
 */
export function breakDatabase(kind: Kind, profile: string): () => void {
  const folder = path.join(profile, 'Default/IndexedDB')
  const whole = profileFolder()
  cpSync(folder, whole, { recursive: true, preserveTimestamps: true })
  const filesIn = (folder: string) => readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter(file => file.isFile())
    .map(file => path.join(file.parentPath, file.name))
  for (const file of filesIn(folder)) {
    if (kind === 'SQLite')
      writeFileSync(file, readFileSync(file).fill(0xA5, 0, 100))
    else if (path.basename(file).startsWith('MANIFEST'))
      rmSync(file)
  }
  return () => filesIn(whole).forEach(file => cpSync(file, path.join(folder, path.relative(whole, file)), { preserveTimestamps: true }))
}

export async function start(kind: Kind, options: { profile?: string, disk?: number, free?: number, chrome?: '157' | 'current' } = {}): Promise<Browser> {
  const browser = await launch({
    extension: 'test',
    chrome: 'current',
    args: KINDS[kind],
    ...options,
  })
  cleanups.push(() => browser.close())
  return browser
}

/** A page with its worker, in which the store runs. */
export async function openPage(browser: Browser, { opens = true } = {}): Promise<{ page: Page, worker: Context }> {
  const page = await browser.page('test.html')
  await vi.waitFor(async () => expect(await page.eval(() => 'modules' in globalThis)).toBe(true), 10_000)
  await page.eval(() => void modules.startTestWorker())
  const worker = await page.worker('tests')
  await vi.waitFor(async () => expect(await worker.eval(() => 'workerModules' in globalThis)).toBe(true), 10_000)
  if (opens)
    expect(await worker.eval(() => workerModules.store.open())).toBe('open')
  return { page, worker }
}

export function add(worker: Context, name: string, edit?: Edit) {
  return worker.eval((name, edit) => workerModules.store.add(name, edit ?? {}), name, edit)
}
export function look(worker: Context, number = 1) {
  return worker.eval(number => workerModules.store.look(number), number)
}
export function everything(worker: Context, number = 1) {
  return worker.eval(number => workerModules.store.everything(number), number)
}
export const begin = (worker: Context) => worker.eval(() => workerModules.store.start())

export function saved(count: number, more: Partial<Saved> = {}): Saved {
  return {
    count,
    secondCopy: 'written',
    oldCopyLeft: false,
    ...more,
  }
}
