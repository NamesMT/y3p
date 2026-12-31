import type { Asked, Said, VaultErrorCode } from './protocol'
import { toUtf8 } from '@y3p/core'
import { beforeEach, expect, it, vi } from 'vitest'
import { valuesInMemory } from '../memory'
import { usePlatform } from '../platform'
import { openVaults } from './client'

// The page's side of a vault, with a worker that only answers.

const calls: Asked[] = []
/** What the worker answers to `openEntry`, `openAll` and `run` */
let refuses: VaultErrorCode | null
/** The keys of the worker that the page has now */
let workers = 0

class FakeWorker {
  onmessage: ((event: { data: Said, ports: [] }) => void) | null = null
  constructor() {
    workers++
  }

  postMessage(asked: Asked): void {
    calls.push(structuredClone(asked))
    const { id, name } = asked
    const results: Record<string, unknown> = {
      numbers: { numbers: [], copyFor: null },
      create: {
        number: 1,
        key: new Uint8Array(32).fill(1),
      },
      copyToNew: {
        number: 2,
        key: new Uint8Array(32).fill(2),
        copied: 0,
      },
    }
    const said: Said = refuses && ['openEntry', 'openAll', 'run'].includes(name)
      ? { type: 'error', id, code: refuses }
      : { type: 'answer', id, result: results[name] }
    queueMicrotask(() => this.onmessage?.({ data: said, ports: [] }))
  }

  terminate(): void {}
}

beforeEach(() => {
  calls.length = 0
  refuses = null
  vi.stubGlobal('document', Object.assign(new EventTarget(), { visibilityState: 'visible' }))
  vi.stubGlobal('addEventListener', () => {})
  usePlatform({
    isWebsite: false,
    local: valuesInMemory(),
    session: valuesInMemory(),
    startWorker: () => new FakeWorker() as unknown as Worker,
    permissions: {
      has: async () => true,
      ask: async () => true,
      keep: async () => {},
    },
    handOver: null,
  })
})

async function page() {
  const vaults = openVaults()
  await vi.waitFor(() => expect(vaults.isReady.value).toBe(true))
  const number = await vaults.create({
    name: 'Home',
    device: 'Laptop',
    password: toUtf8('invented words'),
  })
  return { vaults, number }
}
function typed() {
  return {
    password: toUtf8('invented words'),
  }
}

it('counts wrong tries for an entry with the extra lock together with those of the lock screen', async () => {
  const { vaults, number } = await page()
  refuses = 'WrongCredential'
  for (let tries = 1; tries < 5; tries++)
    expect(await vaults.openEntry(number, 'aa', typed())).toEqual({ type: 'wrong', tries, wait: 0 })
  expect(await vaults.openAll(number, typed())).toEqual({ type: 'wrong', tries: 5, wait: 2000 })
  expect(await vaults.waitFor(number)).toBeGreaterThan(1000)
  const before = calls.length
  expect(await vaults.openEntry(number, 'aa', typed())).toMatchObject({ type: 'wait', tries: 5 })
  expect(calls.slice(before)).toEqual([])
  // Nobody can guess what a passkey gives.
  await expect(vaults.openEntry(number, 'aa', {
    passkey: new Uint8Array(32),
  })).rejects.toThrow('WrongCredential')
})

it('does not count what nobody could check, and wipes all that was typed', async () => {
  const { vaults, number } = await page()
  refuses = 'WrongCredential'
  await vaults.openEntry(number, 'aa', typed())
  refuses = 'TypingMistake'
  const kit = toUtf8('invented kit')
  await expect(vaults.openEntry(number, 'aa', { kit })).rejects.toThrow('TypingMistake')
  expect(kit).toEqual(new Uint8Array(12))
  refuses = 'WrongCredential'
  expect(await vaults.openEntry(number, 'aa', typed())).toMatchObject({ type: 'wrong', tries: 2 })
  refuses = null
  expect(await vaults.openEntry(number, 'aa', typed())).toEqual({ type: 'right' })
  refuses = 'WrongCredential'
  expect(await vaults.openEntry(number, 'aa', typed())).toMatchObject({ type: 'wrong', tries: 1 })
})

it('gives no key for a vault that is not open', async () => {
  const { vaults, number } = await page()
  await vaults.lock(number)
  await expect(vaults.openEntry(number, 'aa', typed())).rejects.toThrow('NotOpen')
  await vaults.closeEntry(number, 'aa')
  await vaults.closeAll(number)
})

it('copies to a new vault in the worker that has the key, and otherwise in one of its own', async () => {
  const { vaults, number } = await page()
  const copy = async () => {
    const before = workers
    await vaults.copyToNewVault(number, {
      name: 'New',
      device: 'Laptop',
      password: toUtf8('the next words'),
      withTrash: true,
    })
    return workers - before
  }
  expect(await copy()).toBe(1)
  await vaults.openAll(number, typed())
  expect(await copy()).toBe(0)
  await vaults.closeAll(number)
  expect(await copy()).toBe(1)
})

it('forgets that it has the key for all entries when the core stopped', async () => {
  const { vaults, number } = await page()
  await vaults.openAll(number, typed())
  refuses = 'NotFound'
  await expect(vaults.run(number, 'versions', 'aa')).rejects.toThrow('NotFound')
  expect(vaults.holdsAll(number)).toBe(true)
  refuses = 'CoreStopped'
  await expect(vaults.run(number, 'versions', 'aa')).rejects.toThrow('CoreStopped')
  expect(vaults.holdsAll(number)).toBe(false)
})
