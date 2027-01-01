import type { Core, Vault } from '@y3p/core'
import type { Draft } from '../store/database'
import type { Saving } from './operations'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { eraseEntries } from '../keys/erase'
import { ownerOf, rowOf } from '../store/testing'
import { drafts } from './forms'
import { giveKeys, Keys } from './locks'
import { edits, shows, viewOf } from './operations'
import { CLOCK } from './unlock'

// All names, passwords and keys are invented.

const START = 1_800_000_000_000
const DAY = 86_400_000

let core: Core
let vault: Vault
let id: string
function setPassword(vault: Vault, value: string) {
  return vault.edit(Uint8Array.fromHex(id), [
    {
      type: 'password',
      value: toUtf8(value),
    },
  ])
}
function savingOf(vault: Vault, more: object = {}) {
  return ({
    vault,
    found: rowOf(),
    changes: {},
    ...more,
  }) as unknown as Saving
}

beforeAll(async () => void (core = await loadCore()))
beforeEach(() => {
  vi.useFakeTimers({
    toFake: ['Date'],
  })
  vi.setSystemTime(START)
  vault = core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock: CLOCK,
  }).vault
  id = vault.addEntry('password', [
    { type: 'name', value: 'Bank' },
    {
      type: 'password',
      value: toUtf8('secret one'),
    },
  ]).toHex()
})
afterEach(() => void vi.useRealTimers())

const list = (vault: Vault) => shows.versions(vault, id)
const texts = (vault: Vault) => list(vault).flatMap(({ field, versions }) => versions.map(version => shows.version(vault, id, field, version.id).text))

/** The same vault on another device */
function fork(name: string): Vault {
  return core.restoreBackup({
    file: vault.seal(null).file,
    credential: {
      type: 'sessionKey',
      key: vault.sessionKey(),
    },
    deviceName: name,
    clock: CLOCK,
  }).vault
}
/** `changes`: how often the newer one was changed since. */
function withConflict(changes = 1): Vault {
  const [left, right] = ['Phone', 'Tablet'].map(fork) as [Vault, Vault]
  vi.setSystemTime(START + DAY)
  setPassword(left, 'secret left')
  vi.setSystemTime(START + 2 * DAY)
  setPassword(right, 'secret right')
  for (let more = 1; more < changes; more++)
    setPassword(right, `secret right ${more}`)
  left.finishRound(left.prepareRound([
    {
      device: right.device(),
      bytes: right.seal(null).file,
    },
  ], null), null)
  return left
}

it('lists the versions with their date and device, and without a secret', () => {
  vi.setSystemTime(START + DAY)
  setPassword(vault, 'secret two')
  expect(list(vault)).toEqual([
    {
      field: 'password',
      versions: [
        {
          id: expect.any(String),
          at: START + DAY,
          device: 'Laptop',
          otp: null,
          current: true,
          conflicting: false,
          goesNext: false,
          unreadable: false,
          locked: false,
        },
        {
          id: expect.any(String),
          at: START,
          device: 'Laptop',
          otp: null,
          current: false,
          conflicting: false,
          goesNext: false,
          unreadable: false,
          locked: false,
        },
      ],
    },
  ])
  expect(JSON.stringify(list(vault))).not.toContain('secret')
  expect(texts(vault)).toEqual(['secret two', 'secret one'])
})

it('says whether a password is the one in use', () => {
  setPassword(vault, 'secret two')
  expect(shows.hasPassword(vault, id, 'secret two')).toBe(true)
  expect(shows.hasPassword(vault, id, 'secret one')).toBe(false)
  expect(shows.hasPassword(vault, vault.addEntry('password', [
    { type: 'name', value: 'Empty' },
  ]).toHex(), 'secret one')).toBe(false)
})

it('lists the settings of a setup key, and the notes', () => {
  id = vault.addEntry('code', [
    {
      type: 'otp',
      secret: new Uint8Array(20).fill(7),
      algorithm: 'sha256',
      digits: 8,
      period: 60,
    },
    {
      type: 'notes',
      value: toUtf8('some words'),
    },
  ]).toHex()
  expect(list(vault).map(({ field, versions }) => [field, versions[0]!.otp])).toEqual([
    [
      'otp',
      { algorithm: 'sha256', digits: 8, period: 60 },
    ],
    ['notes', null],
  ])
  expect(texts(vault)).toEqual(['A4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYH', 'some words'])
})

it('identifies each conflicting passkey by its website and account without exposing the key', async () => {
  const { entry } = vault.createSitePasskey([
    { type: 'name', value: 'Forum' },
  ], {
    rpId: 'forum.example',
    origin: 'https://forum.example',
    challenge: toUtf8('challenge'),
    topOrigin: null,
    prf: null,
  }, {
    userHandle: toUtf8('user 7'),
    userName: 'alex',
    displayName: 'Alex',
  })
  id = entry.toHex()
  const keys = new Keys()
  keys.holdEntry(id, vault.openLock(ownerOf(vault)))
  const key = keys.entry(id)!
  vault.lockEntry(key)
  const phone = fork('Phone')
  for (const device of [vault, phone]) {
    device.unlockEntry(key)
    device.lockEntry(key)
  }
  vault.finishRound(vault.prepareRound([
    {
      device: phone.device(),
      bytes: phone.seal(null).file,
    },
  ], null), null)
  expect(() => list(vault)).toThrow('Locked')
  giveKeys(vault, keys)
  const { versions } = list(vault).find(({ field }) => field === 'sitePasskey')!
  const passkey = { rpId: 'forum.example', userName: 'alex', displayName: 'Alex' }
  const choices = versions.filter(version => version.conflicting)
  expect(choices.map(version => version.sitePasskey)).toEqual([passkey, passkey])
  await edits.chooseVersion(savingOf(vault), id, 'sitePasskey', choices[1]!.id, [])
  expect(list(vault)).toEqual([])
  keys.wipe()
})

it('writes an earlier version again as the newest one', () => {
  setPassword(vault, 'secret two')
  const [{ versions }] = list(vault) as [ReturnType<typeof list>[number]]
  edits.chooseVersion(savingOf(vault), id, 'password', versions[1]!.id, [])
  expect(texts(vault)).toEqual(['secret one', 'secret two', 'secret one'])
  expect(shows.secret(vault, id, 'password')).toEqual({ text: 'secret one' })
})

it.each([
  ['the newest', 0, 'secret right'],
  ['the other', 1, 'secret left'],
] as const)('ends a conflict with %s, and loses neither', (_, at, wanted) => {
  const merged = withConflict()
  const [{ versions }] = list(merged) as [ReturnType<typeof list>[number]]
  expect(versions.map(({ device, current, conflicting }) => [device, current, conflicting])).toEqual([
    ['Tablet', true, true],
    ['Phone', false, true],
    ['Laptop', false, false],
  ])
  edits.chooseVersion(savingOf(merged), id, 'password', versions[at]!.id, [])
  expect(merged.list()[0]!.conflicts).toEqual([])
  expect(shows.secret(merged, id, 'password')).toEqual({ text: wanted })
  expect(texts(merged)).toEqual(expect.arrayContaining(['secret left', 'secret right', 'secret one']))
})

it.each([
  ['the newest', 0],
  ['an earlier one', 3],
])('keeps every value of a conflict, and loses an older one only if the user was told, with %s', (_, at) => {
  const merged = withConflict(10)
  const [{ versions }] = list(merged) as [ReturnType<typeof list>[number]]
  const going = versions.filter(({ goesNext }) => goesNext)
  expect(going.map(({ device, conflicting }) => [device, conflicting])).toEqual([
    ['Laptop', false],
  ])
  const choose = (lost: string[]) => edits.chooseVersion(savingOf(merged), id, 'password', versions[at]!.id, lost)
  expect(() => choose([])).toThrow('Changed')
  expect(texts(merged)).toContain('secret left')

  choose(going.map(({ id }) => id))
  const left = list(merged)[0]!.versions.map(({ id }) => id)
  expect(versions.filter(({ id }) => !left.includes(id))).toEqual(going)
  expect(texts(merged)).toContain('secret left')
})

it('says nothing goes that is only the one being chosen', () => {
  const merged = withConflict(9)
  const [{ versions }] = list(merged) as [ReturnType<typeof list>[number]]
  const going = versions.filter(({ goesNext }) => goesNext)
  expect(going.map(({ device }) => device)).toEqual(['Laptop'])
  edits.chooseVersion(savingOf(merged), id, 'password', going[0]!.id, [])
  expect(texts(merged)).toEqual(expect.arrayContaining(['secret one', 'secret left']))
})

it('says that something changed if a version, or the entry, is gone', () => {
  setPassword(vault, 'secret two')
  const version = list(vault)[0]!.versions[1]!.id
  vault.clearHistory(Uint8Array.fromHex(id), 'password')
  expect(() => shows.version(vault, id, 'password', version)).toThrow('Changed')
  expect(() => edits.chooseVersion(savingOf(vault), id, 'password', version, [])).toThrow('Changed')
  expect(texts(vault)).toEqual(['secret two'])
  id = '00'.repeat(16)
  expect(() => list(vault)).toThrow('NotFound')
})

it('says when a save is from later, which does not say that the clock is wrong now', () => {
  vault.trash(Uint8Array.fromHex(id))
  vi.setSystemTime(START + 40 * DAY)
  const at = (savedAt: number) => viewOf(vault, rowOf({ savedAt }))
  expect(at(Date.now() + DAY)).toMatchObject({ clock: 'fine', savedLater: null, trashDue: 1 })
  expect(at(Date.now() + DAY + 1)).toMatchObject({ clock: 'fine', savedLater: Date.now() + DAY + 1, trashDue: 1 })
})

it('says that the clock looks wrong if another device was later, and then counts nothing in the trash', () => {
  vault.trash(Uint8Array.fromHex(id))
  vi.setSystemTime(START + 40 * DAY)
  vault.renameVault('Later')
  const file = vault.seal(null).file
  vi.setSystemTime(START)
  const restored = core.restoreBackup({
    file,
    credential: {
      type: 'sessionKey',
      key: vault.sessionKey(),
    },
    deviceName: 'Phone',
    clock: CLOCK,
  }).vault
  expect(viewOf(restored, rowOf({ savedAt: START }))).toMatchObject({ clock: 'wrong', savedLater: null, trashDue: 0 })
})

it('erases only the unsaved forms that the user was told of', async () => {
  const kept = new Map<string, Draft>()
  const store = {
    putDraft: async (_: number, _erasure: string | undefined, draft: Draft) => void kept.set(draft.id, draft),
  }
  const start = drafts.startForm({ vault } as never, id)
  for (const draft of ['told', 'later']) {
    await drafts.putDraft({ vault, number: 1, store } as never, {
      ...start,
      draft,
      changes: { secret: `typed ${draft}` },
    })
  }
  vault.trash(Uint8Array.fromHex(id))
  const saving = savingOf(vault, { store })
  await eraseEntries(saving, [id], false, ['told'])
  const change = saving.changes.drafts!.change!
  expect(change(kept.get('told')!)).toBe(null)
  const left = change(kept.get('later')!)!
  const { changes } = await drafts.openDraft({
    vault,
    number: 1,
    store: {
      drafts: async () => [left],
    },
  } as never, 'later')
  expect(changes).toEqual({ secret: 'typed later' })
})
