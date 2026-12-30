import type { ChangedField, DraftView, FormChanges, FormValues } from '@local/ui'
import type { Bytes, Core, Edit, EntrySummary, EntryType, HistoryField, Vault } from '@y3p/core'
import type { Draft } from '../store/database'
import type { Store } from '../store/save'
import type { Saving } from './operations'
import type { DraftingName } from './protocol'
import { toUtf8 } from '@y3p/core'
import { tickFresh } from '../keys/fresh'
import { codeOf, VaultError, wipe } from './protocol'

// Forms in the vault worker: their drafts, and saving them.

/** What a form gives for its draft. */
export interface FormState {
  /** The id of its draft: 16 random bytes. */
  draft: string
  /** `null` for a new entry. */
  entry: string | null
  kind: EntryType
  changes: FormChanges
  /**
   * The values of the entry when the form was opened, sealed as `startForm` gives them: they have the secrets,
   * which no page needs. `null` for a new entry.
   */
  start: string | null
}

/** A form to save. */
export interface Form extends FormState {
  /** What the user chose after `entryGone`. */
  gone?: 'restore' | 'new'
}

export type FormAnswer
  = | { type: 'saved', id: string }
  // For all of these, nothing was saved.
  /** These fields were changed here and elsewhere. `start` has the values that are saved now. */
    | { type: 'changedElsewhere', fields: ChangedField[], start: string }
    | { type: 'entryGone', where: 'trash' | 'erased' }
    | { type: 'wrongSecret', why: 'missing' | 'notSetupKey' }

/** What a form begins with. `values` has no secrets: `secret` and `notes` are empty. */
export interface Started {
  entry: string | null
  kind: EntryType
  values: FormValues
  changes: FormChanges
  start: string | null
}

/** What is in a draft, as JSON. */
interface Kept extends Omit<FormState, 'draft' | 'start'> {
  /** As at the start of the form. `secret` and `notes` only if they are changed. */
  start: Partial<FormValues>
}

const EMPTY: FormValues = {
  name: '',
  account: '',
  secret: '',
  algorithm: 'sha1',
  digits: 6,
  period: 30,
  websites: [],
  expiresOn: null,
  icon: null,
  hue: null,
  notes: '',
}
const SECRETS = ['secret', 'notes'] as const

const keysOf = (changes: FormChanges) => (Object.keys(EMPTY) as (keyof FormValues)[]).filter(key => changes[key] !== undefined)

/** Without `secret` and `notes`, except for those that are changed. */
function withoutSecrets(values: Partial<FormValues>, changes: FormChanges = {}): Partial<FormValues> {
  const rest = { ...values }
  SECRETS.filter(key => changes[key] === undefined).forEach(key => delete rest[key])
  return rest
}

// Sealing.

function seal(vault: Vault, value: object): Bytes {
  // `JSON.stringify` never gives half a character.
  const plain = new TextEncoder().encode(JSON.stringify(value))
  try {
    return vault.sealLocal(vault.device(), 'draft', plain)
  }
  finally {
    plain.fill(0)
  }
}

function open<T>(vault: Vault, device: Uint8Array, sealed: Uint8Array): T {
  const plain = vault.openLocal(device, 'draft', sealed)
  try {
    return JSON.parse(new TextDecoder().decode(plain))
  }
  finally {
    plain.fill(0)
  }
}

/** As text, because all bytes that a page gives are wiped after one call. */
const sealStart = (vault: Vault, values: FormValues): string => seal(vault, values).toHex()

function openStart(vault: Vault, start: string | null): Partial<FormValues> {
  return start === null
    ? {}
    : open(vault, vault.device(), Uint8Array.fromHex(start))
}

const openDraft = (vault: Vault, { device, sealed }: Draft): Kept => open(vault, device, sealed)

// What is saved.

function findEntry(vault: Vault, id: string | null): EntrySummary | undefined {
  return vault.list().find(entry => entry.id.toHex() === id)
}

function valuesOf(vault: Vault, { id, kind, name, account, websites, tokenExpiry, icon, iconHue }: EntrySummary): FormValues {
  const current = (field: HistoryField) => vault.reveal(id, field).find(({ current }) => current)
  const secret = kind && current(kind === 'code'
    ? 'otp'
    : kind)
  return {
    ...EMPTY,
    name,
    account: account ?? '',
    secret: secret?.value ?? '',
    ...secret?.otp,
    websites,
    expiresOn: tokenExpiry === null
      ? null
      : Number(tokenExpiry),
    icon,
    hue: iconHue,
    notes: current('notes')?.value ?? '',
  }
}

function isSame(key: keyof FormValues, a: Partial<FormValues>, b: Partial<FormValues>): boolean {
  const textOf = (values: Partial<FormValues>) => JSON.stringify(key === 'websites'
    ? values.websites?.map(({ address, subdomains }) => [address, subdomains]).sort()
    : values[key])
  return textOf(a) === textOf(b)
}

/** Another password, token or setup key, and not only another way to write it */
function isNewSecret(core: Core, kind: EntryType, wanted: FormChanges, now: FormValues): boolean {
  if (wanted.secret === undefined)
    return false
  if (kind !== 'code')
    return wanted.secret !== now.secret
  const [mine, before] = [
    readSetupKey(core, wanted.secret),
    readSetupKey(core, now.secret),
  ]
  const isNew = !!mine && mine.toHex() !== before?.toHex()
  wipe([mine, before])
  return isNew
}

/** Without the secrets that the vault no longer has: one that was erased does not stay in a draft. */
function onlySaved(vault: Vault, entry: string | null, kind: EntryType, start: Partial<FormValues>): Partial<FormValues> {
  const saved = findEntry(vault, entry)
  const rest = { ...start }
  for (const key of SECRETS) {
    const field = key === 'notes'
      ? key
      : kind === 'code'
        ? 'otp'
        : kind
    if (rest[key] && !(saved && vault.reveal(saved.id, field).some(({ value }) => value === rest[key])))
      delete rest[key]
  }
  return rest
}

/** After something was erased. `null` for a draft of one of these entries. A damaged one stays. */
export function cleanDraft(vault: Vault, draft: Draft, erased: Set<string>): Draft | null {
  let kept: Kept
  try {
    kept = openDraft(vault, draft)
  }
  catch (error) {
    if (codeOf(error) === 'CoreStopped')
      throw error
    return draft
  }
  const { entry, kind, start } = kept
  if (entry !== null && erased.has(entry))
    return null
  return {
    ...draft,
    device: vault.device(),
    sealed: seal(vault, {
      ...kept,
      start: onlySaved(vault, entry, kind, start),
    } satisfies Kept),
  }
}

// Drafts.

/** What works on the drafts of an open vault. It does not change the vault. */
export interface Drafting {
  vault: Vault
  number: number
  /** Of the row that `vault` was opened from, or saved in. */
  erasure: string | undefined
  store: Store
}

/** If the worker ends before it answers, these are asked again: so doing them twice must change nothing. */
export const drafts = {
  /** For a form that edits an entry. */
  startForm({ vault }: Drafting, id: string): Started {
    const entry = findEntry(vault, id)
    if (!entry?.kind || entry.inTrash !== null)
      throw new VaultError('NotFound')
    const values = valuesOf(vault, entry)
    return {
      entry: id,
      kind: entry.kind,
      values: {
        ...EMPTY,
        ...withoutSecrets(values),
      },
      changes: {},
      start: sealStart(vault, values),
    }
  },

  async putDraft({ vault, number, erasure, store }: Drafting, { draft, entry, kind, changes, start }: FormState): Promise<void> {
    await store.putDraft(number, erasure, {
      id: draft,
      device: vault.device(),
      savedAt: Date.now(),
      sealed: seal(vault, {
        entry,
        kind,
        changes,
        start: onlySaved(vault, entry, kind, withoutSecrets(openStart(vault, start), changes)),
      } satisfies Kept),
    })
  },

  async dropDraft({ number, store }: Drafting, id: string): Promise<void> {
    await store.dropDraft(number, id)
  },

  /** All of them, the newest first, also those of forms that are open now. */
  async listDrafts({ vault, number, store }: Drafting): Promise<DraftView[]> {
    const found = await store.drafts(number)
    return found.sort((a, b) => b.savedAt - a.savedAt).map((draft) => {
      const { id, savedAt: at } = draft
      try {
        const { entry, kind, changes, start } = openDraft(vault, draft)
        return {
          id,
          kind,
          name: changes.name ?? start.name ?? '',
          isNew: entry === null,
          entry,
          at,
          opens: true,
        }
      }
      catch (error) {
        if (codeOf(error) === 'CoreStopped')
          throw error
        return {
          id,
          kind: null,
          name: '',
          isNew: false,
          entry: null,
          at,
          opens: false,
        }
      }
    })
  },

  /**
   * A field that the draft has changed is still compared with its value from then, and every other one with that
   * of now, which the user sees in the form.
   */
  async openDraft({ vault, number, store }: Drafting, id: string): Promise<Started> {
    const found = (await store.drafts(number)).find(draft => draft.id === id)
    if (!found)
      throw new VaultError('NoDraft')
    const { entry, kind, changes, start } = openDraft(vault, found)
    const saved = findEntry(vault, entry)
    const now = saved
      ? valuesOf(vault, saved)
      : {
          ...EMPTY,
          ...start,
        }
    const then = Object.fromEntries(keysOf(changes).map(key => [key, start[key]]))
    return {
      entry,
      kind,
      values: {
        ...EMPTY,
        ...withoutSecrets(now),
      },
      changes,
      start: entry === null
        ? null
        : sealStart(vault, {
            ...now,
            ...then,
          }),
    }
  },
} satisfies Record<DraftingName, unknown>

// Saving.

/** See `edits` in `operations.ts`. The draft goes in the same transaction. */
export async function saveForm({ core, vault, found, store, changes: saving }: Saving, form: Form): Promise<FormAnswer> {
  const { draft, entry, kind, changes, gone } = form
  if (!(await store.drafts(found.number)).some(({ id }) => id === draft))
    throw new VaultError('NoDraft')
  const start = openStart(vault, form.start)
  const saved = findEntry(vault, entry)
  const isNew = entry === null || gone === 'new'
  const isInTrash = saved?.inTrash != null
  if (!isNew && (!saved || (isInTrash && gone !== 'restore'))) {
    return {
      type: 'entryGone',
      where: isInTrash ? 'trash' : 'erased',
    }
  }

  const now = saved && !isNew
    ? valuesOf(vault, saved)
    : EMPTY
  let wanted: FormChanges = changes
  if (gone === 'new') {
    // An erased secret does not come back, only what was in the form.
    wanted = {
      ...(saved
        ? valuesOf(vault, saved)
        : withoutSecrets(start)),
      ...changes,
    }
  }
  else if (!isNew) {
    const fields = keysOf(changes)
      .filter(key => !isSame(key, now, start) && !isSame(key, now, changes))
      .map(key => ({ key, mine: changes[key], theirs: now[key] }) as ChangedField)
    if (fields.length) {
      return {
        type: 'changedElsewhere',
        fields,
        start: sealStart(vault, now),
      }
    }
  }
  if (isNew && !wanted.secret?.trim())
    return { type: 'wrongSecret', why: 'missing' }

  const steps = stepsOf(core, kind, wanted, now)
  if ('type' in steps)
    return steps
  try {
    if (isInTrash && !isNew)
      vault.restore(saved!.id)
    // All of them stay in `steps`, which is wiped.
    const [first, ...rest] = steps
    const id = isNew
      ? vault.addEntry(kind, first!)
      : saved!.id
    for (const edits of isNew ? rest : steps)
      vault.edit(id, edits)
    if (!isNew && isNewSecret(core, kind, wanted, now)) {
      tickFresh({ found, changes: saving }, [
        id.toHex(),
      ], true)
    }
    saving.drafts = {
      drop: [draft],
    }
    return {
      type: 'saved',
      id: id.toHex(),
    }
  }
  finally {
    wipe(steps)
  }
}

/**
 * The edits, in the order in which they are written. A website may have one of the copied passwords, so each
 * becomes a version before the one that stays in use.
 */
function stepsOf(core: Core, kind: EntryType, wanted: FormChanges, now: FormValues): Edit[][] | Extract<FormAnswer, { type: 'wrongSecret' }> {
  const copied = kind === 'password'
    ? wanted.copied ?? []
    : []
  const changed = keysOf(wanted).filter(key => !isSame(key, wanted, now))
  const value = {
    ...now,
    ...wanted,
  }
  const edits: Edit[] = []

  if (kind === 'code') {
    if (([
      'secret',
      'algorithm',
      'digits',
      'period',
    ] as const).some(key => changed.includes(key))) {
      const secret = readSetupKey(core, value.secret)
      if (!secret) {
        return {
          type: 'wrongSecret',
          why: value.secret.trim()
            ? 'notSetupKey'
            : 'missing',
        }
      }
      const { algorithm, digits, period } = value
      edits.push({
        type: 'otp',
        secret,
        algorithm,
        digits,
        period,
      })
    }
  }
  else if (changed.includes('secret') || copied.length) {
    edits.push({
      type: kind,
      value: toUtf8(value.secret),
    })
  }

  for (const key of changed) {
    switch (key) {
      case 'name':
        edits.push({ type: 'name', value: value.name })
        break
      case 'account':
        edits.push({ type: 'account', value: value.account || null })
        break
      case 'icon':
        edits.push({ type: 'icon', value: value.icon })
        break
      case 'hue':
        edits.push({ type: 'iconHue', value: value.hue })
        break
      case 'expiresOn':
        edits.push({
          type: 'tokenExpiry',
          value: value.expiresOn === null
            ? null
            : BigInt(value.expiresOn),
        })
        break
      case 'notes':
        edits.push({
          type: 'notes',
          value: toUtf8(value.notes),
        })
        break
      case 'websites':
        edits.push(...websiteEdits(value.websites, now.websites))
    }
  }
  return [
    ...copied.map((password): Edit[] => [
      {
        type: 'password',
        value: toUtf8(password),
      },
    ]),
    // The core refuses an empty list.
    ...(edits.length
      ? [edits]
      : []),
  ]
}

function websiteEdits(wanted: FormValues['websites'], now: FormValues['websites']): Edit[] {
  return [
    ...now
      .filter(({ address }) => !wanted.some(website => website.address === address))
      .map(({ address }): Edit => ({ type: 'removeWebsite', address })),
    ...wanted
      .filter(({ address, subdomains }) => !now.some(website => website.address === address && website.subdomains === subdomains))
      .map((website): Edit => ({ type: 'addWebsite', ...website })),
  ]
}

function readSetupKey(core: Core, text: string): Bytes | null {
  try {
    const typed = toUtf8(text)
    try {
      return core.readSetupKey(typed)
    }
    finally {
      typed.fill(0)
    }
  }
  catch (error) {
    if (codeOf(error) === 'CoreStopped')
      throw error
    return null
  }
}
