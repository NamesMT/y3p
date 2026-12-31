import type { FormChanges } from '@local/ui'
import type { Core, HistoryField, Vault } from '@y3p/core'
import type { Draft } from '../store/database'
import type { Store } from '../store/save'
import type { Form } from './forms'
import type { Saving } from './operations'
import { loadCore, toUtf8 } from '@y3p/core'
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { rowOf } from '../store/testing'
import { drafts, saveForm } from './forms'
import { bytesIn } from './protocol'

// All names, passwords and keys are invented.

const KEY = 'A4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYH'
const OTHER_KEY = 'BAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAI'

let core: Core
let vault: Vault
let kept: Map<string, Draft>
let store: Store

const clock = { storageMs: null, jumpedMs: 0n }
/** Opens a new vault again: hashing its password for each test would be slow. */
let openVault: () => Vault

beforeAll(async () => {
  core = await loadCore()
  const made = core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock,
  }).vault
  const saved = made.seal(null)
  openVault = () => core.unlock({
    saved,
    vaultId: made.id(),
    deviceId: made.device(),
    credential: {
      type: 'sessionKey',
      key: made.sessionKey(),
    },
    clock,
  })
})

beforeEach(() => {
  vault = openVault()
  kept = new Map()
  store = {
    drafts: async () => [
      ...kept.values(),
    ],
    putDraft: async (_number: number, _erasure: string | undefined, draft: Draft) => void kept.set(draft.id, draft),
    dropDraft: async (_number: number, id: string) => void kept.delete(id),
  } as unknown as Store
})

function drafting() {
  return {
    vault,
    number: 1,
    erasure: undefined,
    store,
  }
}

/** Saves a form with its draft, as a page does. */
async function save(form: Partial<Form>) {
  const given: Form = {
    draft: 'a',
    entry: null,
    kind: 'password',
    changes: {},
    start: null,
    ...form,
  }
  await drafts.putDraft(drafting(), given)
  const changes: Saving['changes'] = {}
  const answer = await saveForm({
    core,
    vault,
    found: rowOf(),
    store,
    changes,
  }, given)
  // The draft goes with the save, and only then.
  expect(changes).toEqual(answer.type === 'saved'
    ? {
        drafts: {
          drop: ['a'],
        },
      }
    : {})
  if (answer.type === 'saved')
    kept.delete('a')
  return answer
}
async function add(form: Partial<Form>): Promise<string> {
  const answer = await save(form)
  if (answer.type !== 'saved')
    throw new Error(answer.type)
  return answer.id
}
function newPassword(changes: FormChanges = {}) {
  return add({
    changes: {
      name: 'Shop',
      account: 'ada',
      secret: 'first',
      notes: 'invented notes',
      ...changes,
    },
  })
}
const start = (entry: string) => drafts.startForm(drafting(), entry)
const versions = (id: string, field: HistoryField = 'password') => vault.reveal(Uint8Array.fromHex(id), field).map(({ value }) => value)
const entry = (id: string) => vault.list().find(entry => entry.id.toHex() === id)!
const trash = (id: string) => vault.trash(Uint8Array.fromHex(id))

it('keeps a passkey on the recovery checklist after a password change', async () => {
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
  const id = entry.toHex()
  const form = {
    draft: 'a',
    ...await start(id),
    changes: { secret: 'replacement' },
  }
  await drafts.putDraft(drafting(), form)
  const found = rowOf({
    fresh: {
      from: 2,
      storage: null,
      mark: new Uint8Array(),
      ids: [id],
      done: [],
      refused: 0,
      hasUnknown: false,
    },
  })
  const changes: Saving['changes'] = {}
  const result = await saveForm({ core, vault, found, store, changes }, form)
  expect(result.type).toBe('saved')
  expect(changes.row?.fresh?.done ?? found.fresh?.done).toEqual([])
})

describe('saving', () => {
  it('adds an entry with everything in the form', async () => {
    const code = await add({
      kind: 'code',
      changes: {
        name: 'Bank',
        secret: ' a4dq obyh-A4DQOBYHA4DQOBYHA4DQOBYH ',
        digits: 8,
        websites: [
          { address: 'https://bank.example', subdomains: true },
        ],
        icon: 'x',
        hue: 0,
        notes: 'invented notes',
      },
    })
    expect(entry(code)).toMatchObject({
      name: 'Bank',
      account: null,
      icon: 'x',
      iconHue: 0,
      websites: [
        { address: 'https://bank.example', subdomains: true },
      ],
    })
    expect(vault.reveal(Uint8Array.fromHex(code), 'otp')).toMatchObject([
      {
        value: KEY,
        otp: { algorithm: 'sha1', digits: 8, period: 30 },
      },
    ])
    expect(versions(code, 'notes')).toEqual(['invented notes'])
    const token = await add({
      kind: 'token',
      changes: { name: 'Server', secret: 'invented-token', expiresOn: 20_000 },
    })
    expect(entry(token)).toMatchObject({ kind: 'token', tokenExpiry: 20_000n })
  })

  it('writes only what was changed', async () => {
    const id = await newPassword({
      websites: [
        { address: 'https://a.example', subdomains: false },
        { address: 'https://b.example', subdomains: false },
        { address: 'https://c.example', subdomains: false },
      ],
    })
    const first = await start(id)
    const second = await start(id)
    await save({
      ...first,
      changes: { account: '', secret: 'second' },
    })
    await save({
      ...second,
      changes: {
        name: 'Shop 2',
        websites: [
          { address: 'https://d.example', subdomains: false },
          { address: 'https://b.example', subdomains: true },
          { address: 'https://a.example', subdomains: false },
        ],
      },
    })
    expect(entry(id)).toMatchObject({ name: 'Shop 2', account: null })
    expect(entry(id).websites.toSorted((a, b) => a.address < b.address
      ? -1
      : 1)).toEqual([
      { address: 'https://a.example', subdomains: false },
      { address: 'https://b.example', subdomains: true },
      { address: 'https://d.example', subdomains: false },
    ])
    expect(versions(id)).toEqual(['second', 'first'])
    expect(versions(id, 'notes')).toEqual(['invented notes'])
  })

  it('keeps the setup key if only the digits change', async () => {
    const id = await add({
      kind: 'code',
      changes: { name: 'Bank', secret: KEY },
    })
    await save({
      ...await start(id),
      changes: { digits: 7 },
    })
    expect(vault.reveal(Uint8Array.fromHex(id), 'otp')[0]).toMatchObject({
      value: KEY,
      otp: { algorithm: 'sha1', digits: 7, period: 30 },
    })
  })

  it.each([
    [
      { secret: 'A4DQOBY1' },
      'notSetupKey',
    ],
    [
      { secret: ' - ' },
      'notSetupKey',
    ],
    [
      { secret: ' ' },
      'missing',
    ],
    [{}, 'missing'],
  ] as const)('says what is wrong with the setup key of %o', async (changes, why) => {
    expect(await save({
      kind: 'code',
      changes: { name: 'Bank', ...changes },
    })).toEqual({ type: 'wrongSecret', why })
    expect(vault.list()).toEqual([])
  })

  it.each(['new', 'edited'])('wipes all secrets that it gave to the core for a %s entry', async (which) => {
    const form = which === 'new'
      ? {}
      : await start(await newPassword())
    const given = [
      vi.spyOn(vault, 'addEntry'),
      vi.spyOn(vault, 'edit'),
    ]
    await add({
      ...form,
      changes: {
        copied: ['a', 'b'],
        secret: 'c',
        notes: 'more notes',
      },
    })
    const bytes = bytesIn(given.map(({ mock }) => mock.calls.map(call => call[1])))
    expect(bytes.map(({ length }) => length)).toEqual([1, 1, 1, 10])
    expect(bytes.flatMap(bytes => [...bytes]).filter(byte => byte !== 0)).toEqual([])
  })

  it('never saves without a draft', async () => {
    const saving = {
      core,
      vault,
      found: rowOf(),
      store,
      changes: {},
    }
    await expect(saveForm(saving, {
      draft: 'a',
      entry: null,
      kind: 'code',
      changes: { secret: KEY },
      start: null,
    })).rejects.toThrow('NoDraft')
  })
})

describe('an entry that was changed elsewhere', () => {
  it('gives both values of each field that both have changed, and changes nothing', async () => {
    const id = await newPassword()
    const mine = await start(id)
    await save({
      ...await start(id),
      changes: { name: 'Theirs', secret: 'theirs', notes: 'same' },
    })
    const before = vault.list()
    const changes = {
      name: 'Mine',
      account: 'mine',
      secret: 'mine',
      notes: 'same',
    }
    const answer = await save({ ...mine, changes })
    expect(answer).toEqual({
      type: 'changedElsewhere',
      fields: [
        { key: 'name', mine: 'Mine', theirs: 'Theirs' },
        { key: 'secret', mine: 'mine', theirs: 'theirs' },
      ],
      start: expect.any(String),
    })
    expect(vault.list()).toEqual(before)
    expect(versions(id)).toEqual(['theirs', 'first'])

    // The page takes it as the new start.
    const { start: now } = answer as { start: string }
    expect(await save({ ...mine, start: now, changes })).toEqual({ type: 'saved', id })
    expect(entry(id)).toMatchObject({ name: 'Mine', account: 'mine' })
    expect(versions(id)).toEqual(['mine', 'theirs', 'first'])
  })

  it('compares setup keys and digits too, and websites in any order', async () => {
    const websites = ['a', 'b'].map(name => ({ address: `https://${name}.example`, subdomains: false }))
    const id = await add({
      kind: 'code',
      changes: { name: 'Bank', secret: KEY, websites },
    })
    const mine = await start(id)
    await save({
      ...await start(id),
      changes: { secret: OTHER_KEY, digits: 8 },
    })
    expect(await save({
      ...mine,
      changes: {
        period: 60,
        digits: 7,
        websites: websites.toReversed().slice(1),
      },
    })).toMatchObject({
      fields: [
        { key: 'digits', mine: 7, theirs: 8 },
      ],
    })
  })

  it('is still found through a draft that was opened again', async () => {
    const id = await newPassword()
    const mine = await start(id)
    await drafts.putDraft(drafting(), {
      ...mine,
      draft: 'later',
      changes: { name: 'Mine' },
    })
    await save({
      ...await start(id),
      changes: { name: 'Theirs', account: 'theirs' },
    })
    const again = await drafts.openDraft(drafting(), 'later')
    expect(again).toMatchObject({
      entry: id,
      changes: { name: 'Mine' },
      values: {
        name: 'Theirs',
        account: 'theirs',
        secret: '',
        notes: '',
      },
    })
    expect(await save(again)).toMatchObject({
      fields: [
        { key: 'name', mine: 'Mine', theirs: 'Theirs' },
      ],
    })
    // The user has seen the account of now.
    expect(await save({
      ...again,
      changes: { account: 'mine' },
    })).toEqual({ type: 'saved', id })
  })
})

describe('an entry that is gone', () => {
  it('is restored, or saved as a new one with what it had', async () => {
    const id = await newPassword()
    const form = {
      ...await start(id),
      changes: { account: 'mine' },
    }
    trash(id)
    expect(await save(form)).toEqual({ type: 'entryGone', where: 'trash' })
    const copy = await add({ ...form, gone: 'new' })
    expect(copy).not.toBe(id)
    expect(entry(copy)).toMatchObject({ name: 'Shop', account: 'mine', inTrash: null })
    expect(versions(copy)).toEqual(['first'])
    expect(entry(id).inTrash).not.toBe(null)
    expect(await save({ ...form, gone: 'restore' })).toEqual({ type: 'saved', id })
    expect(entry(id)).toMatchObject({ account: 'mine', inTrash: null })
  })

  it('does not come back with its secrets after it was erased', async () => {
    const id = await newPassword()
    const form = {
      ...await start(id),
      changes: { account: 'mine' },
    }
    trash(id)
    vault.erase(Uint8Array.fromHex(id))
    expect(await save(form)).toEqual({ type: 'entryGone', where: 'erased' })
    expect(await save({ ...form, gone: 'restore' })).toEqual({ type: 'entryGone', where: 'erased' })
    expect(await save({ ...form, gone: 'new' })).toEqual({ type: 'wrongSecret', why: 'missing' })
    const copy = await add({
      ...form,
      changes: { ...form.changes, secret: 'typed again' },
      gone: 'new',
    })
    expect(entry(copy)).toMatchObject({ name: 'Shop', account: 'mine' })
    expect(versions(copy)).toEqual(['typed again'])
    expect(versions(copy, 'notes')).toEqual([])
  })
})

describe('copied passwords', () => {
  it('become earlier versions, the oldest first', async () => {
    const id = await newPassword()
    await save({
      ...await start(id),
      changes: {
        copied: ['a', 'b'],
        secret: 'c',
        secretCopied: true,
        name: 'Shop 2',
      },
    })
    expect(versions(id)).toEqual(['c', 'b', 'a', 'first'])
    expect(entry(id).name).toBe('Shop 2')
    expect(versions(await newPassword({
      copied: ['a', 'b'],
      secret: 'c',
      secretCopied: false,
    }))).toEqual(['c', 'b', 'a'])
  })

  it('leave the saved one in use if the form has no other', async () => {
    const id = await newPassword()
    await save({
      ...await start(id),
      changes: {
        copied: ['a'],
      },
    })
    expect(versions(id)).toEqual(['first', 'a', 'first'])
  })

  it('are all there if there were 10', async () => {
    const id = await newPassword()
    const copied = Array.from({ length: 10 }, (_, at) => `copied ${at}`)
    await save({
      ...await start(id),
      changes: { copied },
    })
    expect(versions(id)).toEqual(expect.arrayContaining([...copied, 'first']))
    expect(versions(id)[0]).toBe('first')
  })
})

describe('a draft', () => {
  it('has no secret that was not changed, and nothing that can be read without the vault', async () => {
    const id = await newPassword()
    await drafts.putDraft(drafting(), {
      ...await start(id),
      draft: 'a',
      changes: { name: 'Mine' },
    })
    const { device, sealed } = kept.get('a')!
    const text = new TextDecoder().decode(vault.openLocal(device, 'draft', sealed))
    expect(JSON.parse(text)).toMatchObject({
      entry: id,
      changes: { name: 'Mine' },
      start: { name: 'Shop' },
    })
    expect(text).not.toMatch(/first|invented/)
    expect(new TextDecoder('latin1').decode(sealed)).not.toMatch(/Mine|Shop/)
  })

  it('is listed with what the user needs to know, also if it is damaged', async () => {
    const id = await newPassword()
    const give = (draft: string, form: Partial<Form>) => drafts.putDraft(drafting(), {
      entry: null,
      kind: 'code',
      changes: {},
      start: null,
      ...form,
      draft,
    })
    await give('edited', {
      ...await start(id),
      changes: { account: 'mine' },
    })
    await give('new', {
      changes: { name: 'Bank' },
    })
    await give('damaged', {})
    kept.get('damaged')!.sealed[40]! ^= 1
    ;['edited', 'new', 'damaged'].forEach((id, at) => kept.get(id)!.savedAt = at)
    expect(await drafts.listDrafts(drafting())).toEqual([
      {
        id: 'damaged',
        kind: null,
        name: '',
        isNew: false,
        entry: null,
        at: 2,
        opens: false,
      },
      {
        id: 'new',
        kind: 'code',
        name: 'Bank',
        isNew: true,
        entry: null,
        at: 1,
        opens: true,
      },
      {
        id: 'edited',
        kind: 'password',
        name: 'Shop',
        isNew: false,
        entry: id,
        at: 0,
        opens: true,
      },
    ])
    await expect(drafts.openDraft(drafting(), 'damaged')).rejects.toThrow('Damaged')
    await expect(drafts.openDraft(drafting(), 'none')).rejects.toThrow('NoDraft')
  })

  it('opens again for a new entry, and for one that was erased', async () => {
    await drafts.putDraft(drafting(), {
      draft: 'new',
      entry: null,
      kind: 'code',
      changes: { name: 'Bank', secret: KEY },
      start: null,
    })
    expect(await drafts.openDraft(drafting(), 'new')).toMatchObject({
      entry: null,
      start: null,
      changes: { name: 'Bank', secret: KEY },
    })
    const id = await newPassword()
    await drafts.putDraft(drafting(), {
      ...await start(id),
      draft: 'erased',
      changes: { account: 'mine' },
    })
    trash(id)
    vault.erase(Uint8Array.fromHex(id))
    const again = await drafts.openDraft(drafting(), 'erased')
    expect(again.values).toMatchObject({ name: 'Shop', account: 'ada' })
    expect(await save(again)).toEqual({ type: 'entryGone', where: 'erased' })
  })

  it('is no form for an entry in the trash', async () => {
    const id = await newPassword()
    trash(id)
    await expect((async () => start(id))()).rejects.toThrow('NotFound')
  })
})
