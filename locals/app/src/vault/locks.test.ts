import type { Bytes, Core, Edit, EntryType, Vault } from '@y3p/core'
import type { Draft } from '../store/database'
import type { Store } from '../store/save'
import type { Row } from '../store/second'
import type { Form, FormState } from './forms'
import type { Saving } from './operations'
import { loadCore, toUtf8 } from '@y3p/core'
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { forge } from '../../../../packages/core/src/testing'
import { plainFile } from '../backup/plain'
import { credentialOf, recover } from '../backup/restore'
import { approved, keyOf as sessionKeyOf } from '../keys/access'
import { copyVault } from '../keys/copy'
import { newKit } from '../keys/kit'
import { sealLeft, unsealedIn } from '../keys/lock'
import { lockFrom } from '../keys/passkey'
import { copyId, pack } from '../store/second'
import { ownerOf, rowOf } from '../store/testing'
import { mergeFiles } from '../sync/merge'
import { drafts } from './forms'
import { giveKeys, Keys, neededKey, valueOf } from './locks'
import { edits, shows, viewOf } from './operations'
import { codeOf, VaultError } from './protocol'
import { CLOCK, unlock } from './unlock'

// Entries with the extra lock, with the vault worker as far as it runs here: what is saved is opened again for each call.
// All names, passwords and keys are invented.

const SECRETS = /pineapple|GEZDGNBV|hidden notes/

let core: Core
let made: { row: Row, key: Bytes }
let row: Row
let keys: Keys
let copies: Map<string, Bytes | null>
let kept: Map<string, Draft>

function text(type: 'password' | 'notes', value: string): Edit {
  return {
    type,
    value: toUtf8(value),
  }
}
const OTP: Edit = {
  type: 'otp',
  secret: toUtf8('12345678901234567890'),
  algorithm: 'sha256',
  digits: 8,
  period: 60,
}

beforeAll(async () => {
  core = await loadCore()
  const { vault } = core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock: CLOCK,
  })
  made = {
    row: rowOf({
      ...vault.seal(null),
      vaultId: vault.id(),
      deviceId: vault.device(),
      secretKey: vault.secretKey(),
    }),
    key: vault.sessionKey(),
  }
})
beforeEach(() => {
  row = structuredClone(made.row)
  keys = new Keys()
  copies = new Map()
  kept = new Map()
})

const store = {
  copies: async () => [...copies].map(([id, file]) => ({ id, file })),
  drafts: async () => [
    ...kept.values(),
  ],
  putDraft: async (_number: number, erasure: string | undefined, draft: Draft) => {
    expect(erasure).toBe(row.erasure)
    kept.set(draft.id, draft)
  },
} as unknown as Store

function open(): Vault {
  const vault = unlock(core, row, { type: 'sessionKey', key: made.key })
  giveKeys(vault, keys)
  return vault
}

/** Like `save` in `serve.ts` and the store after it */
async function save<T>(change: (saving: Saving) => T | Promise<T>): Promise<T> {
  const vault = open()
  const found = structuredClone(row)
  const changes: Saving['changes'] = {}
  const given = await change({ core, vault, found, store, changes })
  for (const { id, file } of changes.copies ?? []) {
    if (file)
      copies.set(id, file)
    else
      copies.delete(id)
  }
  const sealed = vault.needsSaving()
    ? vault.seal(found)
    : null
  if (sealed)
    copies.set(copyId(found), changes.replaced ?? found.file)
  for (const draft of [
    ...kept.values(),
  ]) {
    const next = changes.drafts?.change
      ? changes.drafts.change(draft)
      : draft
    if (!next || changes.drafts?.drop?.includes(draft.id))
      kept.delete(draft.id)
    else
      kept.set(draft.id, next)
  }
  row = {
    ...found,
    ...sealed,
    ...changes.row,
    save: { count: found.save.count + 1, id: `${found.save.count + 1}` },
  }
  vault.lock()
  return given
}

function read<T>(run: (vault: Vault) => T): T {
  const vault = open()
  try {
    return run(vault)
  }
  finally {
    vault.lock()
  }
}

async function reading<T>(run: (vault: Vault) => Promise<T>): Promise<T> {
  const vault = open()
  try {
    return await run(vault)
  }
  finally {
    vault.lock()
  }
}

const codeWith = async (run: () => unknown) => await Promise.try(run).then(() => 'worked', codeOf)

/** What `openAll` and `openEntry` do */
function openAll(): void {
  read(vault => keys.holdAll(vault.openLock(ownerOf(vault))))
}
function openEntry(id: string): void {
  read(vault => keys.holdEntry(id, vault.openLock(ownerOf(vault))))
}

const add = (kind: EntryType, ...values: Edit[]) => save(({ vault }) => vault.addEntry(kind, values).toHex())
const edit = (id: string, ...values: Edit[]) => save(({ vault }) => vault.edit(Uint8Array.fromHex(id), values))

/** After these changes. No key is held afterwards. */
async function lockIt(id: string, ...values: Edit[]): Promise<void> {
  if (values.length)
    await edit(id, ...values)
  openEntry(id)
  await save(saving => edits.lockEntry(saving, id))
  keys.wipe()
}

/** Its password was changed once before it got the lock. No key is held afterwards. */
async function locked(kind: 'password' | 'code' = 'password'): Promise<string> {
  const id = await add(kind, { type: 'name', value: 'Shop' }, text('notes', 'hidden notes'), kind === 'code'
    ? OTP
    : text('password', 'old pineapple'))
  if (kind === 'password')
    await edit(id, text('password', 'new pineapple'))
  await lockIt(id)
  return id
}

const viewed = (id: string) => read(vault => viewOf(vault, row).entries.find(entry => entry.id === id)!)
const password = (id: string) => read(vault => shows.secret(vault, id, 'password'))

function drafting(vault: Vault) {
  return {
    vault,
    number: 1,
    erasure: row.erasure,
    store,
  }
}
const start = (id: string) => read(vault => drafts.startForm(drafting(vault), id))
function put(state: Partial<FormState>) {
  return reading(vault => drafts.putDraft(drafting(vault), {
    draft: 'a',
    entry: null,
    kind: 'password',
    changes: {},
    start: null,
    ...state,
  }))
}
/** What a form does for "Show" */
const showIn = (form: Pick<FormState, 'entry' | 'kind' | 'start'>, what: 'secret' | 'notes' = 'secret') => read(vault => drafts.showInForm(drafting(vault), form, what))
const opened = (id: string) => reading(vault => drafts.openDraft(drafting(vault), id))
/** As a page does it: the draft gives the start for the save. */
async function saveForm(form: Partial<Form>) {
  const start = await put(form)
  return await save(saving => edits.saveForm(saving, {
    draft: 'a',
    kind: 'password',
    changes: {},
    entry: null,
    ...form,
    start,
  }))
}

/** What whoever has the vault open can read in a sealed value */
function outside(sealed: Uint8Array): string {
  return read(vault => new TextDecoder().decode(vault.openLocal(vault.device(), 'draft', sealed)))
}

const inStart = (start: string | null) => outside(Uint8Array.fromHex(start!.split('.')[1]!))

describe('the keys', () => {
  it('stay when the vault is opened again, and are gone after they are dropped', async () => {
    const id = await locked()
    expect(await codeWith(() => password(id))).toBe('Locked')
    openEntry(id)
    expect(password(id)).toEqual({ text: 'new pineapple' })
    await save(({ vault }) => vault.renameVault('Again'))
    expect(password(id)).toEqual({ text: 'new pineapple' })
    keys.dropEntry(id)
    expect(await codeWith(() => password(id))).toBe('Locked')
  })

  it('are only for the entry that was asked for, or for all until these are dropped', async () => {
    const [one, other] = [await locked(), await locked()]
    openEntry(one)
    expect(await codeWith(() => password(other))).toBe('Locked')
    openAll()
    expect(password(other)).toEqual({ text: 'new pineapple' })
    keys.dropAll()
    expect(await codeWith(() => password(other))).toBe('Locked')
    // The form of the first one is still open.
    expect(password(one)).toEqual({ text: 'new pineapple' })
    keys.wipe()
    expect(await codeWith(() => password(one))).toBe('Locked')
  })

  it('come from the passkey only with its second secret', async () => {
    const id = await locked()
    const secrets = {
      key: new Uint8Array(32).fill(5),
      lock: new Uint8Array(32).fill(6),
    }
    await save(saving => edits.addPasskey(saving, {
      password: toUtf8('invented words'),
    }, { id: 'aa', salt: 'bb', lockSalt: 'cc' }, secrets))
    // It goes through the packed row as it is.
    const packed = new TextDecoder('latin1').decode(await pack(row))
    expect(packed).toContain('lockSalt')
    expect(packed).not.toContain(secrets.lock.toBase64())
    expect(await codeWith(() => read(vault => lockFrom(vault, row, secrets.key)))).toBe('WrongCredential')
    read(vault => keys.holdEntry(id, lockFrom(vault, row, secrets.lock)))
    expect(password(id)).toEqual({ text: 'new pineapple' })
    row.passwordId = 'another'
    expect(await codeWith(() => read(vault => lockFrom(vault, row, secrets.lock)))).toBe('WrongCredential')
  })
})

describe('an entry with the extra lock', () => {
  it('is in every list, which says so', async () => {
    const [id, code, other] = [
      await locked(),
      await locked('code'),
      await add('code', OTP),
    ]
    expect(viewed(id)).toMatchObject({
      name: 'Shop',
      locked: true,
      partlyLocked: false,
      sealed: ['notes', 'password'],
    })
    expect(viewed(code)).toMatchObject({ locked: true, period: null })
    expect(viewed(other)).toMatchObject({ locked: false, sealed: [], period: 60 })
    // Also with the key: the list of all codes is no action on one entry.
    for (const hold of [
      () => {},
      openAll,
    ]) {
      hold()
      expect(Object.keys(read(vault => shows.codes(vault, [id, code, other])))).toEqual([other])
    }
    expect(read(vault => shows.code(vault, code))).toMatchObject({
      code: expect.stringMatching(/^\d{8}$/),
    })
  })

  it('needs the key for each of these', async () => {
    const id = await locked()
    const code = await locked('code')
    const form = await start(id)
    const compared = async (saving: Saving) => {
      const { save } = await edits.compare(saving, new Blob([row.file]))
      return save
    }
    const { tick, device } = read(vault => vault.reveal(Uint8Array.fromHex(id), 'password')).at(-1)!.stamp
    const version = `${tick}-${device.toHex()}`
    const all: [string, () => unknown, unknown?][] = [
      [
        'secret',
        () => password(id),
      ],
      [
        'notes',
        () => read(vault => shows.secret(vault, id, 'notes')),
      ],
      [
        'code',
        () => read(vault => shows.code(vault, code)),
      ],
      [
        'versions',
        () => read(vault => shows.versions(vault, id)),
      ],
      [
        'version',
        () => read(vault => shows.version(vault, id, 'password', version)),
      ],
      [
        'versions of the vault',
        () => read(vault => vault.revealLocked(neededKey(vault, id), 'password')),
      ],
      [
        'addWebsite',
        () => save(saving => edits.addWebsite(saving, id, 'https://shop.example')),
      ],
      [
        'putDraft',
        () => put({
          ...form,
          changes: { secret: 'typed pineapple' },
        }),
      ],
      [
        'compare',
        () => save(compared),
      ],
      [
        'plainFile',
        () => read(vault => plainFile(vault, 'json')),
      ],
      [
        'copyVault',
        () => read(vault => copyVault(core, null, vault, {
          name: 'New',
          device: 'Laptop',
          password: toUtf8('the next words'),
          withTrash: true,
        }).vault.lock()),
      ],
      [
        'lockEntry',
        () => save(saving => edits.lockEntry(saving, id)),
      ],
      [
        'unlockEntry',
        () => save(saving => edits.unlockEntry(saving, id)),
      ],
    ]
    for (const [name, run] of all)
      expect(await codeWith(run), name).toBe('Locked')
    openAll()
    for (const [name, run, code = 'worked'] of all)
      expect(await codeWith(run), name).toBe(code)
  })

  it('takes an earlier version again, and stays sealed', async () => {
    const id = await locked()
    openEntry(id)
    const [{ versions }] = read(vault => shows.versions(vault, id)) as [ReturnType<typeof shows.versions>[number]]
    expect(versions.map(({ unreadable }) => unreadable)).toEqual([false, false])
    await save(saving => edits.chooseVersion(saving, id, 'password', versions[1]!.id, []))
    expect(password(id)).toEqual({ text: 'old pineapple' })
    expect(viewed(id)).toMatchObject({
      partlyLocked: false,
      sealed: ['notes', 'password'],
    })
  })

  it('is as any other after the lock was taken off', async () => {
    const id = await locked()
    openEntry(id)
    await save(saving => edits.unlockEntry(saving, id))
    expect(viewed(id)).toMatchObject({ locked: false, sealed: [] })
    expect(password(id)).toEqual({ text: 'new pineapple' })
    keys.wipe()
    // A new password needs no key, although the earlier ones do.
    expect(await saveForm({
      ...await start(id),
      changes: { secret: 'next' },
    })).toEqual({ type: 'saved', id })
    openEntry(id)
    expect(password(id)).toEqual({ text: 'next' })
  })

  it('says which version does not open, and shows the others', async () => {
    const id = await locked()
    const file = forge(row.file, made.key, 1, (plain) => {
      // The sealed values are byte strings of 104 bytes. The notes come first, then the versions of the password.
      const sealed = [
        ...plain.keys(),
      ].filter(at => plain[at] === 0x58 && plain[at + 1] === 104)
      expect(sealed).toHaveLength(3)
      plain[sealed[2]! + 50]! ^= 1
    })
    row = {
      ...row,
      file,
      state: { ...row.state },
    }
    const vault = core.openBackup({
      file,
      credential: { type: 'sessionKey', key: made.key },
    })
    keys.holdAll(core.openLock({
      file,
      credential: credentialOf({
        password: toUtf8('invented words'),
      }, row),
    }))
    giveKeys(vault, keys)
    const { versions } = shows.versions(vault, id).find(({ field }) => field === 'password')!
    expect(versions.map(({ unreadable }) => unreadable).sort()).toEqual([false, true])
    for (const { id: version, unreadable } of versions) {
      expect(await codeWith(() => shows.version(vault, id, 'password', version))).toBe(unreadable
        ? 'Damaged'
        : 'worked')
    }
    expect(shows.secret(vault, id, 'notes')).toEqual({ text: 'hidden notes' })
  })
})

describe('a form', () => {
  it('works without the key as long as no secret is changed, and has none', async () => {
    const id = await locked()
    const form = await start(id)
    expect(form.values).toMatchObject({ name: 'Shop', secret: '', notes: '' })
    expect(inStart(form.start)).not.toMatch(SECRETS)
    expect(await saveForm({
      ...form,
      changes: { name: 'Shop 2', account: 'alex', icon: 'x' },
    })).toEqual({ type: 'saved', id })
    expect(viewed(id)).toMatchObject({
      name: 'Shop 2',
      account: 'alex',
      locked: true,
      partlyLocked: false,
    })
    for (const changes of [
      { secret: 'typed pineapple' },
      { notes: 'more hidden notes' },
      {
        copied: ['typed pineapple'],
      },
    ])
      expect(await codeWith(() => saveForm({ ...form, changes }))).toBe('Locked')
    // Nor can somebody at an open vault have the password filled into a page of their own.
    expect(await codeWith(() => saveForm({
      ...form,
      changes: {
        websites: [
          { address: 'https://other.example', subdomains: false },
        ],
      },
    }))).toBe('Locked')
  })

  it('leaves no secret outside of what the key opens', async () => {
    const id = await locked()
    const form = await start(id)
    openEntry(id)
    form.start = showIn(form).start
    const changes = {
      name: 'Mine',
      secret: 'typed pineapple',
      notes: 'typed hidden notes',
      copied: ['copied pineapple'],
    }
    const next = await put({ ...form, changes })
    expect(inStart(next)).not.toMatch(SECRETS)
    const { sealed } = kept.get('a')!
    expect(outside(sealed)).toContain('Mine')
    expect(outside(sealed)).not.toMatch(SECRETS)

    keys.wipe()
    expect(await reading(vault => drafts.listDrafts(drafting(vault)))).toMatchObject([
      { name: 'Mine', entry: id, opens: true },
    ])
    expect(await codeWith(() => opened('a'))).toBe('Locked')
    openEntry(id)
    const again = await opened('a')
    expect(again.changes).toEqual(changes)
    expect(inStart(again.start)).not.toMatch(SECRETS)
    expect(await saveForm(again)).toEqual({ type: 'saved', id })
    expect(password(id)).toEqual({ text: 'typed pineapple' })
    expect(viewed(id)).toMatchObject({
      partlyLocked: false,
      sealed: ['notes', 'password'],
    })
    keys.wipe()
    expect(await codeWith(() => password(id))).toBe('Locked')
  })

  it('finds what was changed elsewhere since the user saw it', async () => {
    const id = await locked()
    const form = await start(id)
    openEntry(id)
    const shown = showIn(form)
    expect(shown.text).toBe('new pineapple')
    expect(inStart(shown.start)).not.toMatch(SECRETS)
    // Before anything is typed
    await save(saving => saving.vault.editLocked(keys.entry(id)!, [
      text('password', 'their pineapple'),
    ]))
    const changes = { secret: 'my pineapple' }
    const elsewhere = {
      type: 'changedElsewhere',
      fields: [
        { key: 'secret', mine: 'my pineapple', theirs: 'their pineapple' },
      ],
    }
    expect(await saveForm({ ...form, start: shown.start, changes })).toMatchObject(elsewhere)
    // Nor does a draft say that the user has seen what is saved now.
    expect(await saveForm({ ...form, changes })).toMatchObject(elsewhere)
    expect(await saveForm({
      ...form,
      start: showIn(form).start,
      changes,
    })).toEqual({ type: 'saved', id })
  })

  it('gets the key before it shows anything, also if there is nothing', async () => {
    const id = await add('code', { type: 'name', value: 'Shop' }, OTP)
    openEntry(id)
    await save(saving => edits.lockEntry(saving, id))
    keys.wipe()
    const form = await start(id)
    expect(await codeWith(() => showIn(form, 'notes'))).toBe('Locked')
    openEntry(id)
    const { text, settings } = showIn(form, 'notes')
    expect(text).toBe('')
    expect(settings).toEqual({ algorithm: 'sha256', digits: 8, period: 60 })
  })

  it('takes a new setup key for one that does not open', async () => {
    const id = await add('code', { type: 'name', value: 'Shop' }, OTP)
    openEntry(id)
    await save(saving => edits.lockEntry(saving, id))
    const file = forge(row.file, made.key, 1, (plain) => {
      const sealed = [
        ...plain.keys(),
      ].filter(at => plain[at] === 0x58 && plain[at + 1] === 104)
      expect(sealed).toHaveLength(1)
      plain[sealed[0]! + 50]! ^= 1
    })
    row = {
      ...row,
      file,
      state: {
        ...row.state,
        file: new Uint8Array(await crypto.subtle.digest('SHA-256', file)),
      },
    }
    const form = {
      ...await start(id),
      kind: 'code' as const,
    }
    const { text: shown, settings, start: next } = showIn(form)
    expect(shown).toBeNull()
    expect(settings).toEqual({ algorithm: 'sha1', digits: 6, period: 30 })
    form.start = next
    expect(await codeWith(() => saveForm({
      ...form,
      changes: { digits: 8 },
    }))).toBe('Damaged')
    expect(await saveForm({
      ...form,
      changes: { secret: 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP' },
    })).toMatchObject({ type: 'saved', id })
    expect(read(vault => vault.revealLocked(keys.entry(id)!, 'otp'))[0]).toMatchObject({
      value: 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP',
      otp: settings,
    })
  })

  it('knows the settings of a setup key only with the key', async () => {
    const id = await locked('code')
    expect((await start(id)).values).toMatchObject({ algorithm: 'sha1', digits: 6, period: 30 })
    openEntry(id)
    const form = await start(id)
    expect(form.values).toMatchObject({
      secret: '',
      algorithm: 'sha256',
      digits: 8,
      period: 60,
    })
    expect(inStart(form.start)).not.toContain('sha256')
    await saveForm({
      ...form,
      changes: { digits: 7 },
    })
    expect(read(vault => vault.revealLocked(keys.entry(id)!, 'otp'))[0]).toMatchObject({
      value: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ',
      otp: { algorithm: 'sha256', digits: 7, period: 60 },
    })
  })

  it('of an entry in the trash is restored with its key, or a new one with that for all, which gets the lock too', async () => {
    const id = await locked()
    const form = await start(id)
    await save(saving => edits.trash(saving, [id]))
    openEntry(id)
    form.start = showIn(form).start
    const changes = { secret: 'typed pineapple' }
    expect(await saveForm({ ...form, changes })).toEqual({ type: 'entryGone', where: 'trash' })
    expect(await codeWith(() => saveForm({ ...form, changes, gone: 'new' }))).toBe('Locked')
    openAll()
    const copy = await saveForm({
      ...form,
      changes: { name: 'Copy' },
      gone: 'new',
    }) as { id: string }
    expect(viewed(copy.id)).toMatchObject({
      name: 'Copy',
      locked: true,
      partlyLocked: false,
      sealed: ['notes', 'password'],
    })
    expect(password(copy.id)).toEqual({ text: 'new pineapple' })
    expect(await saveForm({ ...form, changes, gone: 'restore' })).toEqual({ type: 'saved', id })
    expect(password(id)).toEqual({ text: 'typed pineapple' })

    // And of one that was erased.
    const next = await put({
      ...await start(id),
      changes,
    })
    await save(saving => edits.trash(saving, [id]))
    await save(({ vault }) => vault.erase(Uint8Array.fromHex(id)))
    keys.wipe()
    expect(outside(kept.get('a')!.sealed)).not.toMatch(SECRETS)
    expect(await codeWith(() => opened('a'))).toBe('Locked')
    openAll()
    const again = await opened('a')
    expect(again).toMatchObject({ entry: id, changes })
    expect(await saveForm({ ...again, start: next })).toEqual({ type: 'entryGone', where: 'erased' })
    const last = await saveForm({ ...again, gone: 'new' }) as { id: string }
    expect(viewed(last.id)).toMatchObject({ locked: true, partlyLocked: false })
    expect(password(last.id)).toEqual({ text: 'typed pineapple' })
  })

  it('that was open before the entry got the lock keeps none of its secrets', async () => {
    const id = await add('password', text('password', 'first pineapple'))
    const form = await start(id)
    expect(inStart(form.start)).toMatch(SECRETS)
    openEntry(id)
    await save(saving => edits.lockEntry(saving, id))
    keys.wipe()
    const next = await put({
      ...form,
      changes: { name: 'Mine' },
    })
    expect(inStart(next)).not.toMatch(SECRETS)
    expect(outside(kept.get('a')!.sealed)).not.toMatch(SECRETS)
    expect(await codeWith(() => put({
      ...form,
      changes: { secret: 'x' },
    }))).toBe('Locked')
  })
})

it.each([
  {
    copied: ['copied pineapple'],
  },
  { secretCopied: true },
])('a draft from before a sync brought the lock needs the key for what was copied: %o', async (changes) => {
  const id = await add('password', text('password', 'first pineapple'))
  await put({
    ...await start(id),
    changes,
  })
  // As a merge does it, which cannot seal the draft
  const before = structuredClone(kept.get('a')!)
  await lockIt(id)
  kept.set('a', before)
  expect(await codeWith(() => opened('a'))).toBe('Locked')
  openEntry(id)
  expect((await opened('a')).changes).toEqual(changes)
})

describe('a form of an entry whose lock was taken off', () => {
  async function unlocked(kind: 'password' | 'code' = 'password'): Promise<string> {
    const id = await locked(kind)
    openEntry(id)
    await save(saving => edits.unlockEntry(saving, id))
    keys.wipe()
    return id
  }

  it('shows what is in use without the key', async () => {
    const id = await unlocked()
    const form = await start(id)
    expect(showIn(form).text).toBe('new pineapple')
    expect(showIn(form, 'notes').text).toBe('hidden notes')
    expect((await start(await unlocked('code'))).values).toMatchObject({ algorithm: 'sha256', digits: 8, period: 60 })
  })

  it('finds what another page has changed', async () => {
    const id = await unlocked()
    const form = await start(id)
    await edit(id, text('password', 'their pineapple'), text('notes', 'their notes'))
    expect(await saveForm({
      ...form,
      changes: { secret: 'my pineapple', notes: '' },
    })).toMatchObject({
      type: 'changedElsewhere',
      fields: [
        { key: 'secret', theirs: 'their pineapple' },
        { key: 'notes', theirs: 'their notes' },
      ],
    })
    // Also after its draft was opened again
    const again = await opened('a')
    expect(await saveForm(again)).toMatchObject({ type: 'changedElsewhere' })
    const mine = {
      ...await start(id),
      draft: 'b',
      changes: { secret: 'my pineapple' },
    }
    await put(mine)
    expect(await saveForm(await opened('b'))).toEqual({ type: 'saved', id })
  })
})

describe('a form that is open while the entry gets the lock', () => {
  const addPlain = () => add('password', text('password', 'first pineapple'), text('notes', 'hidden notes'))

  it.each([
    {
      changes: { notes: '' },
      theirs: text('notes', 'their notes'),
    },
    {
      changes: { secret: 'my pineapple' },
      theirs: text('password', 'their pineapple'),
    },
  ])('needs the key to compare %j', async ({ changes, theirs }) => {
    const id = await addPlain()
    const form = {
      draft: 'a',
      ...await start(id),
      changes,
    }
    // Between the draft and the save
    const given = await put(form)
    await lockIt(id, theirs)
    const saveIt = () => save(saving => edits.saveForm(saving, { ...form, start: given }))
    expect(await codeWith(saveIt)).toBe('Locked')
    openEntry(id)
    expect(await saveIt()).toMatchObject({ type: 'changedElsewhere' })
  })

  it('asks nothing if nobody has changed the value, also after a draft without it', async () => {
    const id = await addPlain()
    const form = await start(id)
    await lockIt(id)
    form.start = await put({
      ...form,
      changes: { name: 'Mine' },
    })
    openEntry(id)
    const changes = { name: 'Mine', secret: 'my pineapple', notes: '' }
    form.start = await put({ ...form, changes })
    keys.wipe()
    openEntry(id)
    // Nor after the vault was locked in between.
    expect(await saveForm(await opened('a'))).toEqual({ type: 'saved', id })
    expect(password(id)).toEqual({ text: 'my pineapple' })
  })

  it('asks if somebody has, also after the other secret was shown', async () => {
    const id = await addPlain()
    const form = await start(id)
    await lockIt(id, text('password', 'their pineapple'), text('notes', 'their notes'))
    form.start = await put({
      ...form,
      changes: { name: 'Mine' },
    })
    openEntry(id)
    form.start = showIn(form).start
    expect(await saveForm({
      ...form,
      changes: { notes: 'my notes' },
    })).toMatchObject({
      type: 'changedElsewhere',
      fields: [
        { key: 'notes', theirs: 'their notes' },
      ],
    })
  })
})

it('a form stays usable when this device takes a new id', async () => {
  const id = await locked()
  const plain = await add('password', text('password', 'first'))
  const forms = [
    {
      ...await start(id),
      changes: { name: 'Mine' },
    },
    {
      ...await start(plain),
      changes: { secret: 'second' },
    },
  ]
  // The same vault, as `asNewDevice` leaves it
  const copy = core.restoreBackup({
    file: row.file,
    credential: { type: 'sessionKey', key: made.key },
    deviceName: 'Laptop',
    clock: CLOCK,
  }).vault
  row = {
    ...row,
    ...copy.seal(null),
    deviceId: copy.device(),
  }
  for (const form of forms)
    expect(await saveForm(form)).toEqual({ type: 'saved', id: form.entry })
})

describe('putting the lock on', () => {
  const reads = (file: Bytes, id: string) => codeWith(() => read((vault) => {
    const copy = vault.openCopy(file)
    return copy.reveal(Uint8Array.fromHex(id), 'password').map(valueOf)
  }))

  it('seals the earlier copies, the file that is replaced and the drafts', async () => {
    const id = await add('password', { type: 'name', value: 'Shop' }, text('password', 'old pineapple'))
    const other = await add('password', text('password', 'another'))
    await edit(id, text('password', 'new pineapple'))
    await put({
      ...await start(id),
      changes: { secret: 'typed pineapple' },
    })
    await put({
      ...await start(other),
      draft: 'other',
      changes: { secret: 'typed' },
    })
    expect(outside(kept.get('a')!.sealed)).toMatch(SECRETS)
    const before = structuredClone(kept.get('other')!)
    const { erasure } = row
    openEntry(id)
    expect(await save(saving => edits.lockEntry(saving, id))).toEqual({ unsealedCopies: 0, copies: [] })
    expect(row.erasure).not.toBe(erasure)
    // The first one is from before the entry.
    expect(await Promise.all([
      ...copies.values(),
    ].map(file => reads(file!, id)))).toEqual([
      'NotFound',
      'Locked',
      'Locked',
      'Locked',
    ])
    expect(outside(kept.get('a')!.sealed)).not.toMatch(SECRETS)
    expect((await opened('a')).changes).toEqual({ secret: 'typed pineapple' })
    expect(kept.get('other')).toEqual(before)
  })

  it('keeps a copy that fails, and says it, but offers none that an old password needs', async () => {
    const id = await add('password', text('password', 'old pineapple'))
    copies.set('damaged', toUtf8('no vault'))
    copies.set('needed', toUtf8('no vault either'))
    copies.set('gone', null)
    row.oldAccess = { password: 'needed' }
    openEntry(id)
    const answer = await save(saving => edits.lockEntry(saving, id))
    expect(answer).toEqual({
      unsealedCopies: 3,
      copies: ['damaged', 'gone'],
    })
    expect(copies.get('damaged')).toEqual(toUtf8('no vault'))
    await save(saving => edits.deleteCopies(saving, [...answer.copies, 'needed']))
    expect(copies.has('damaged')).toBe(false)
    expect(copies.has('gone')).toBe(false)
    expect(copies.has('needed')).toBe(true)
  })

  it('leaves a copy that opens with the old password as a way in, and that password gives the key', async () => {
    const id = await add('password', text('password', 'old pineapple'))
    const file = row.file
    const old = copyId(row)
    // As if another device had changed it, with the file from before kept here.
    await save(({ vault }) => vault.changePassword(ownerOf(vault), toUtf8('other words'), 'lowMemory'))
    row.oldAccess = { password: old }
    expect(copies.get(old)).toEqual(file)
    const typed = () => ({
      password: toUtf8('invented words'),
    })
    const openOld = async () => {
      const vault = open()
      keys.holdEntry(id, await approved({ found: row, store }, typed(), approval => vault.openLock(approval)))
    }
    await openOld()
    await save(saving => edits.lockEntry(saving, id))
    expect(await reads(copies.get(old)!, id)).toBe('Locked')
    keys.wipe()
    expect(await sessionKeyOf(core, row, typed(), store.copies.bind(store, 1))).toEqual({ key: made.key, isOld: true })
    await openOld()
    expect(password(id)).toEqual({ text: 'old pineapple' })
    // A strict kit would not work with it.
    expect(await codeWith(() => save(saving => newKit(saving, typed(), 'strict')))).toBe('ConfirmAccess')
  })

  /** As a sync does it: the phone locks it, and this device has never had the key. */
  async function lockedByPhone(id: string): Promise<void> {
    const phone = core.restoreBackup({
      file: row.file,
      credential: { type: 'sessionKey', key: made.key },
      deviceName: 'Phone',
      clock: CLOCK,
    }).vault
    phone.lockEntry(phone.openLock(ownerOf(phone)).entry(Uint8Array.fromHex(id)))
    const device = phone.device()
    row.sync = {
      id: 'x',
      type: 'server',
      address: 'https://sync.example',
      place: new Uint8Array(),
      known: {},
    }
    await save(saving => mergeFiles(saving, 'x', [
      {
        device,
        bytes: phone.seal(null).file,
        tag: 'a',
      },
    ], [
      device.toHex(),
    ], null, []))
  }

  it('that came with a sync seals the copies and drafts here as soon as the key is there', async () => {
    const id = await add('password', { type: 'name', value: 'Bank' }, text('password', 'old pineapple'))
    await add('password', text('password', 'another'))
    await put({
      ...await start(id),
      changes: { secret: 'typed pineapple' },
    })
    await lockedByPhone(id)
    expect(viewed(id)).toMatchObject({ locked: true, partlyLocked: false, unsealedHere: true })
    expect(row.unsealed).toEqual([id])
    expect(outside(kept.get('a')!.sealed)).toMatch(SECRETS)

    // Without the key, nothing happens.
    await save(sealLeft)
    expect(row.unsealed).toEqual([id])
    openEntry(id)
    let hasBoth
    await save(async (saving) => {
      await sealLeft(saving)
      hasBoth = saving.changes.bothCopies
    })
    expect(hasBoth).toBe(true)
    expect(row.unsealed).toBeUndefined()
    expect(viewed(id).unsealedHere).toBeUndefined()
    expect(outside(kept.get('a')!.sealed)).not.toMatch(SECRETS)
    for (const file of [
      ...copies.values(),
    ].slice(1))
      expect(await reads(file!, id)).toBe('Locked')
  })

  it('ends if a draft cannot be read for now, and leaves a damaged one', async () => {
    const id = await add('password', text('password', 'old pineapple'))
    await put({
      ...await start(id),
      changes: { secret: 'typed pineapple' },
    })
    const draft = kept.get('a')!
    openEntry(id)
    for (const [code, given] of [
      ['OutOfMemory', 'OutOfMemory'],
      ['Damaged', 'worked'],
    ] as const) {
      expect(await codeWith(() => save(async (saving) => {
        await edits.lockEntry(saving, id)
        vi.spyOn(saving.vault, 'openLocal').mockImplementation(() => {
          throw new VaultError(code)
        })
        // As in the transaction
        expect(saving.changes.drafts!.change!(draft)).toBe(draft)
      }))).toBe(given)
    }
  })

  describe('and then taking another state of the vault', () => {
    let id: string
    let plain: Bytes
    beforeEach(async () => {
      id = await add('password', text('password', 'old pineapple'))
      plain = row.file
      await lockIt(id)
      copies = new Map([
        ['sealed', row.file],
      ])
    })
    /** Of the second copy, which has the lock */
    async function unsealed(): Promise<string[] | undefined> {
      const { save } = await recover(core, store, row, null, {
        password: toUtf8('invented words'),
      })
      expect(save.row.erasure).not.toBe(row.erasure)
      return save.row.unsealed
    }

    it('says nothing if all is sealed', async () => {
      expect(await unsealed()).toBeUndefined()
    })

    it('remembers an entry of which an earlier copy has a secret', async () => {
      copies.set('plain', plain)
      expect(await unsealed()).toEqual([id])
    })

    it('remembers all of them if an earlier copy only takes a new password and does not open', async () => {
      copies.set('strange', forge(plain, made.key, 1, all => all.fill(0xFF, 4, 5)))
      expect(await unsealed()).toEqual([id])
      expect(copies.has('strange')).toBe(true)
    })

    it('remembers an entry with a draft from before the lock', async () => {
      const { file } = row
      row.file = plain
      await put({
        ...await start(id),
        changes: { secret: 'typed pineapple' },
      })
      row.file = file
      expect(await unsealed()).toEqual([id])
    })

    it('counts a file that stays and does not open', async () => {
      expect(await reading(vault => unsealedIn(vault, [null], async () => []))).toEqual([id])
    })
  })

  it('that came with a sync stays a thing to do if a copy fails, until the user is told', async () => {
    const id = await add('password', text('password', 'old pineapple'))
    copies.set('damaged', toUtf8('no vault'))
    await lockedByPhone(id)
    openEntry(id)
    await save(sealLeft)
    expect(viewed(id)).toMatchObject({ unsealedHere: true })
    expect(await save(saving => edits.lockEntry(saving, id))).toEqual({
      unsealedCopies: 1,
      copies: ['damaged'],
    })
    expect(viewed(id).unsealedHere).toBeUndefined()
  })

  it('happens to what another device brought, with the next change of a secret', async () => {
    const id = await add('password', text('password', 'old pineapple'))
    // Another device writes a password before it hears of the lock.
    const phone = core.restoreBackup({
      file: row.file,
      credential: { type: 'sessionKey', key: made.key },
      deviceName: 'Phone',
      clock: CLOCK,
    }).vault
    phone.edit(Uint8Array.fromHex(id), [
      text('password', 'pineapple from the phone'),
    ])
    openEntry(id)
    await save(saving => edits.lockEntry(saving, id))
    keys.wipe()
    await save(({ vault, found, changes }) => {
      vault.finishRound(vault.prepareRound([
        {
          device: phone.device(),
          bytes: phone.seal(null).file,
        },
      ], null), found)
      changes.row = {
        deviceId: vault.device(),
      }
    })
    expect(viewed(id)).toMatchObject({ locked: true, partlyLocked: true })
    // No key for the name alone, and it stays as it is.
    expect(await saveForm({
      ...await start(id),
      changes: { name: 'Shop' },
    })).toEqual({ type: 'saved', id })
    expect(viewed(id)).toMatchObject({ name: 'Shop', partlyLocked: true })
    openEntry(id)
    expect(await saveForm({
      ...await start(id),
      changes: { secret: 'last pineapple' },
    })).toEqual({
      type: 'saved',
      id,
      unsealed: { unsealedCopies: 0, copies: [] },
    })
    expect(kept.size).toBe(0)
    expect(viewed(id)).toMatchObject({ partlyLocked: false })
    for (const file of [
      ...copies.values(),
    ].slice(1))
      expect(await reads(file!, id)).toBe('Locked')
  })
})

it('erases versions without the key, also from a draft that nobody can look into', async () => {
  const id = await locked()
  const form = await start(id)
  openEntry(id)
  await put({
    ...form,
    changes: { secret: 'typed pineapple' },
  })
  keys.wipe()
  await save(saving => edits.clearVersions(saving, id, 'password', false))
  expect(JSON.parse(outside(kept.get('a')!.sealed)).sealed).toEqual({
    changes: expect.any(String),
  })
  openEntry(id)
  expect(read(vault => shows.versions(vault, id))[0]!.versions).toHaveLength(1)
  // What was typed is still there, and the form asks which one stays.
  const again = await opened('a')
  expect(again.changes).toEqual({ secret: 'typed pineapple' })
  expect(await saveForm(again)).toMatchObject({ type: 'changedElsewhere' })
})

describe('another copy', () => {
  it('is compared and brought back with the key for all entries', async () => {
    const id = await locked()
    const before = new Blob([row.file])
    openAll()
    await save(saving => saving.vault.editLocked(keys.entry(id)!, [
      text('password', 'next pineapple'),
    ]))
    const { save: compared, differences } = await save(saving => edits.compare(saving, before))
    expect(differences).toMatchObject([
      {
        id,
        canTake: true,
        there: { locked: true },
        now: { locked: true },
        fields: [
          { field: 'password' },
        ],
      },
    ])
    expect(JSON.stringify(differences)).not.toMatch(SECRETS)
    // It names the save, so nothing may be saved in between.
    const { save: last } = await save(saving => edits.compare(saving, before))
    expect(last).not.toBe(compared)
    const now = `${row.save.id}-${last.split('-')[1]}`
    const show = (side: 'here' | 'there') => reading(vault => edits.revealCopy({ vault, found: row, store } as Saving, before, now, { id, key: '0', side }))
    expect(await show('there')).toMatchObject({ text: 'new pineapple' })
    expect(await show('here')).toMatchObject({ text: 'next pineapple' })
    await save(saving => edits.bringBack(saving, before, now, [
      {
        id,
        keys: ['0'],
      },
    ]))
    expect(password(id)).toEqual({ text: 'new pineapple' })
    expect(viewed(id)).toMatchObject({ partlyLocked: false })
  })

  it('is a new vault, where the lock stays on', async () => {
    const id = await locked()
    openAll()
    const { vault, ...copied } = read(vault => copyVault(core, null, vault, {
      name: 'New',
      device: 'Laptop',
      password: toUtf8('the next words'),
      withTrash: true,
    }))
    expect(copied).toMatchObject({ copied: 1, refused: [] })
    expect(vault.list()).toMatchObject([
      { locked: true, partlyLocked: false },
    ])
    expect(await codeWith(() => shows.secret(vault, id, 'password'))).toBe('Locked')
    expect(shows.hasPassword(vault, id, 'new pineapple')).toBeNull()
    const there = new Keys()
    there.holdAll(vault.openLock(ownerOf(vault, 'the next words')))
    giveKeys(vault, there)
    expect(shows.secret(vault, id, 'password')).toEqual({ text: 'new pineapple' })
    expect(shows.hasPassword(vault, id, 'new pineapple')).toBe(true)
  })
})

it('counts a secret with the lock as another one in an import', async () => {
  await locked()
  const entry = {
    kind: 'password' as const,
    edits: [
      { type: 'name', value: 'Shop' } as Edit,
      text('password', 'new pineapple'),
    ],
  }
  expect(read(vault => shows.lookFor(vault, [entry]))).toMatchObject([
    { already: 'sameName', withEntry: 'Shop' },
  ])
  // This one has no lock any more, but its earlier versions have.
  const id = await locked()
  openEntry(id)
  await save(saving => edits.unlockEntry(saving, id))
  keys.wipe()
  expect(read(vault => shows.lookFor(vault, [
    {
      ...entry,
      edits: [
        ...entry.edits,
        text('notes', 'hidden notes'),
      ],
      earlier: [
        text('password', 'old pineapple'),
      ],
    },
  ]))).toMatchObject([
    {
      already: 'same',
      id,
      differs: ['earlier'],
    },
  ])
})
