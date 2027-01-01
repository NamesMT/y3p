import type { ChangedField, DraftView, FormChanges, FormValues } from '@local/ui'
import type { Bytes, Core, Edit, EntrySummary, EntryType, HistoryField, RevealedVersion, Vault } from '@y3p/core'
import type { Unsealed } from '../keys/lock'
import type { Draft } from '../store/database'
import type { Store } from '../store/save'
import type { Saving } from './operations'
import type { DraftingName } from './protocol'
import { toUtf8 } from '@y3p/core'
import { tickFresh } from '../keys/fresh'
import { sealAfter } from '../keys/lock'
import { editEntry, isLocked, keyOf, lockOf, neededKey, revealSome } from './locks'
import { codeOf, VaultError, wipe } from './protocol'
import { currentCodes, keepsCodes, linesOf, recoveryCodesOf } from './recovery-codes'
import { idOf } from './versions'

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
  /** `unsealed`: only if the save put the extra lock on something that had none. */
  = | { type: 'saved', id: string, unsealed?: Unsealed }
  // For all of these, nothing was saved.
  /** These fields were changed here and elsewhere. `start` has the values that are saved now. */
    | { type: 'changedElsewhere', fields: ChangedField[], start: string }
    | { type: 'entryGone', where: 'trash' | 'erased' }
    | { type: 'wrongSecret', why: 'missing' | 'notSetupKey' }

/**
 * What a form begins with. `values` has no secrets: `secret` and `notes` are empty. Of an entry with the extra lock whose
 * key is not there, `algorithm`, `digits` and `period` are not known either, and have the usual values.
 */
export interface Started {
  entry: string | null
  kind: EntryType
  values: FormValues
  changes: FormChanges
  start: string | null
}

/** What the saved secret or notes are, once the form has the key that they need. */
export interface ShownInForm {
  /** Empty if there is nothing, and `null` if it has the extra lock and does not open. */
  text: string | null
  /** Of a setup key with the extra lock: before, the form did not have them. */
  settings?: Pick<FormValues, 'algorithm' | 'digits' | 'period'>
  /** From now on, with what is shown: later changes are compared with that. */
  start: string | null
}

/** Values at one moment. What is not known is missing, and `null` is what the vault no longer had. */
type Then = { [K in keyof FormValues]?: FormValues[K] | null }

/** What is behind `start`, as JSON. */
interface Start {
  /** The entry had the extra lock at some time since the form was opened. */
  isLocked: boolean
  values: Then
  /** Which versions were in use then. Without a value, only this tells whether anybody has changed it since. */
  seen: Seen
}

/** The id of the version in use, also of one that needs a key. `null` without any. */
type Seen = Record<SecretKey, string | null>
type SecretKey = typeof SECRETS[number]
const NOTHING_SEEN: Seen = { secret: null, notes: null, recoveryCodes: null }

/** What is in a draft, as JSON. */
interface Kept extends Omit<FormState, 'draft' | 'start'> {
  isLocked: boolean
  /** As at the start of the form. Secrets only if they are changed. */
  start: Then
}

/** How the secrets of an entry with the extra lock are stored: apart, and sealed with its key too. In hex. */
interface Sealed<T extends string> { sealed?: Partial<Record<T, string>> }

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
  recoveryCodes: '',
}
const SECRETS = ['secret', 'notes', 'recoveryCodes'] as const
const SETTINGS = ['algorithm', 'digits', 'period'] as const
/** What the extra lock protects. A setup key is sealed with its settings. */
const LOCKED = [
  ...SECRETS,
  ...SETTINGS,
] as const
function secretsOf(isLocked: boolean) {
  return isLocked
    ? LOCKED
    : SECRETS
}

const keysOf = (changes: FormChanges) => (Object.keys(EMPTY) as (keyof FormValues)[]).filter(key => changes[key] !== undefined)

/** Without secrets, except for those that are changed. */
function withoutSecrets<T extends Then>(values: T, isLocked: boolean, changes: FormChanges = {}): T {
  const rest = { ...values }
  secretsOf(isLocked).filter(key => changes[key] === undefined).forEach(key => delete rest[key])
  return rest
}

// Sealing.

function sealJson(value: object, seal: (plain: Uint8Array) => Bytes): Bytes {
  // `JSON.stringify` never gives half a character.
  const plain = new TextEncoder().encode(JSON.stringify(value))
  try {
    return seal(plain)
  }
  finally {
    plain.fill(0)
  }
}

function readJson<T>(plain: Uint8Array): T {
  try {
    return JSON.parse(new TextDecoder().decode(plain))
  }
  finally {
    plain.fill(0)
  }
}

const seal = (vault: Vault, value: object): Bytes => sealJson(value, plain => vault.sealLocal(vault.device(), 'draft', plain))

function open<T>(vault: Vault, device: Uint8Array, sealed: Uint8Array): T {
  return readJson(vault.openLocal(device, 'draft', sealed))
}

const isSecret = ([name, value]: [string, unknown]): boolean => value !== undefined && [...LOCKED, 'copied', 'secretCopied'].includes(name)

/** Takes the secrets out, sealed with the key of the entry. `Locked` if there are any, and no key. */
function hide<T extends object>(vault: Vault, entry: string, value: T): [rest: T, sealed?: string] {
  const all = Object.entries(value)
  const secrets = all.filter(isSecret)
  if (!secrets.length)
    return [value]
  const key = neededKey(vault, entry)
  return [
    Object.fromEntries(all.filter(one => !isSecret(one))) as T,
    sealJson(Object.fromEntries(secrets), plain => key.sealDraft(plain)).toHex(),
  ]
}

function show(vault: Vault, entry: string | null, sealed: string | undefined): object {
  return sealed === undefined
    ? {}
    : readJson(neededKey(vault, entry!).openDraft(Uint8Array.fromHex(sealed)))
}

/** As text, because all bytes that a page gives are wiped after one call. */
function sealStart(vault: Vault, entry: string, { isLocked, values, seen }: Start): string {
  const [rest, sealed] = isLocked
    ? hide(vault, entry, values)
    : [values]
  const all = seal(vault, {
    isLocked,
    values: rest,
    seen,
    sealed: { values: sealed },
  } satisfies Start & Sealed<'values'>)
  // This device can take a new id while the form is open.
  return `${vault.device().toHex()}.${all.toHex()}`
}

/** Without the key, the secrets of an entry with the extra lock are not known. */
function openStart(vault: Vault, entry: string | null, start: string | null): Start {
  if (start === null) {
    return {
      isLocked: false,
      values: {},
      seen: NOTHING_SEEN,
    }
  }
  const [device, all] = start.split('.').map(part => Uint8Array.fromHex(part)) as [Bytes, Bytes]
  const { isLocked, values, seen, sealed } = open<Start & Sealed<'values'>>(vault, device, all)
  if (entry !== null && keyOf(vault, entry))
    Object.assign(values, show(vault, entry, sealed?.values))
  const saved = findEntry(vault, entry)
  if (saved) {
    const [now, seenNow] = [
      valuesOf(vault, saved),
      seenIn(vault, saved),
    ]
    // The lock never gives a version another id.
    for (const key of LOCKED) {
      const secret = (SECRETS as readonly string[]).includes(key)
        ? key as SecretKey
        : 'secret'
      if (values[key] === undefined && now[key] !== undefined && seen[secret] === seenNow[secret])
        Object.assign(values, { [key]: now[key] })
    }
  }
  return { isLocked, values, seen }
}

type StoredDraft = Kept & Sealed<'changes' | 'start'>

/** For an entry with the extra lock, nothing that needs its key is outside of what that key opens. */
function sealDraft(vault: Vault, { isLocked, entry, kind, changes, start }: Kept): Bytes {
  const [openChanges, sealedChanges] = isLocked
    ? hide(vault, entry!, changes)
    : [changes]
  const [openStart, sealedStart] = isLocked
    ? hide(vault, entry!, start)
    : [start]
  return seal(vault, {
    entry,
    kind,
    isLocked,
    changes: openChanges,
    start: openStart,
    sealed: { changes: sealedChanges, start: sealedStart },
  } satisfies StoredDraft)
}

/** Without what needs the key of an entry with the extra lock */
const readDraft = (vault: Vault, { device, sealed }: Draft): StoredDraft => open(vault, device, sealed)

/** `Locked` if it needs the key of its entry. */
function openDraft(vault: Vault, draft: Draft): Kept {
  const { entry, kind, isLocked, changes, start, sealed } = readDraft(vault, draft)
  return {
    entry,
    kind,
    isLocked,
    changes: {
      ...changes,
      ...show(vault, entry, sealed?.changes),
    },
    start: {
      ...start,
      ...show(vault, entry, sealed?.start),
    },
  }
}

/** `null` for one that is damaged, or that only a newer version can read. */
export function readable<T>(read: () => T): T | null {
  try {
    return read()
  }
  catch (error) {
    if (['CoreStopped', 'OutOfMemory'].includes(codeOf(error)))
      throw error
    return null
  }
}

/** After these entries got the extra lock, whose keys are there. A damaged one stays. */
export function lockDraft(vault: Vault, draft: Draft, ids: string[]): Draft {
  const kept = readable(() => {
    const { entry } = readDraft(vault, draft)
    return entry !== null && ids.includes(entry)
      ? openDraft(vault, draft)
      : null
  })
  return kept
    ? {
        ...draft,
        device: vault.device(),
        sealed: sealDraft(vault, {
          ...kept,
          isLocked: true,
          start: withoutSecrets(kept.start, true, kept.changes),
        }),
      }
    : draft
}

// What is saved.

function findEntry(vault: Vault, id: string | null): EntrySummary | undefined {
  return vault.list().find(entry => entry.id.toHex() === id)
}

/** The secret of a form, as a field of the vault */
function fieldOf(key: SecretKey, kind: EntryType): HistoryField {
  if (key === 'recoveryCodes')
    return 'siteRecoveryCodes'
  return key === 'notes'
    ? key
    : kind === 'code'
      ? 'otp'
      : kind
}

function currentOf(vault: Vault, { id, kind }: EntrySummary, key: SecretKey): RevealedVersion | undefined {
  return kind
    ? revealSome(vault, id.toHex(), fieldOf(key, kind)).find(({ current }) => current)
    : undefined
}

function seenIn(vault: Vault, entry: EntrySummary): Seen {
  return Object.fromEntries(SECRETS.map((key) => {
    const version = currentOf(vault, entry, key)
    return [
      key,
      version
        ? idOf(version)
        : null,
    ]
  })) as Seen
}

/** Without the secrets that need a key that is not there, and without those that do not open. */
function valuesOf(vault: Vault, entry: EntrySummary): Partial<FormValues> {
  const { kind, name, account, websites, tokenExpiry, icon, iconHue } = entry
  const isKnown = kind && (!isLocked(entry) || keyOf(vault, entry.id.toHex()))
  /** `null` if it is not known. Earlier ones can stay sealed after the lock was taken off. */
  function current(key: SecretKey): RevealedVersion | null | undefined {
    const found = currentOf(vault, entry, key)
    return !isKnown || found?.locked || found?.unreadable
      ? null
      : found
  }
  const [secret, notes, recoveryCodes] = [
    current('secret'),
    current('notes'),
    current('recoveryCodes'),
  ]
  const { algorithm, digits, period } = EMPTY
  return {
    name,
    account: account ?? '',
    ...secret !== null && {
      algorithm,
      digits,
      period,
      ...secret?.otp,
      secret: secret?.value ?? '',
    },
    websites,
    expiresOn: tokenExpiry === null
      ? null
      : Number(tokenExpiry),
    icon,
    hue: iconHue,
    ...notes !== null && { notes: notes?.value ?? '' },
    ...recoveryCodes !== null && { recoveryCodes: recoveryCodes?.value ?? '' },
  }
}

/** For something that `valuesOf` could not give */
function notKnown(vault: Vault, entry: string | null): VaultError {
  return new VaultError(entry !== null && keyOf(vault, entry)
    ? 'Damaged'
    : 'Locked')
}

function isSame(key: keyof FormValues, a: Then, b: Then): boolean {
  const textOf = (values: Then) => JSON.stringify(key === 'websites'
    ? values.websites?.map(({ address, subdomains }) => [address, subdomains]).sort()
    : values[key])
  return textOf(a) === textOf(b)
}

/** Another password, token or setup key, and not only another way to write it */
function isNewSecret(core: Core, kind: EntryType, wanted: FormChanges, now: Partial<FormValues>): boolean {
  if (wanted.secret === undefined)
    return false
  if (kind !== 'code')
    return wanted.secret !== now.secret
  const [mine, before] = [
    readSetupKey(core, wanted.secret),
    readSetupKey(core, now.secret ?? ''),
  ]
  const isNew = !!mine && mine.toHex() !== before?.toHex()
  wipe([mine, before])
  return isNew
}

/**
 * Without the secrets that the vault no longer has: one that was erased does not stay in a draft. Nor does one of which
 * nobody can tell that without a key.
 */
function onlySaved(vault: Vault, entry: string | null, kind: EntryType, start: Then): Then {
  const saved = findEntry(vault, entry)
  const rest = { ...start }
  for (const key of SECRETS) {
    if (rest[key] && !(saved && revealSome(vault, entry!, fieldOf(key, kind)).some(({ value }) => value === rest[key])))
      delete rest[key]
  }
  return rest
}

/** The entry of a draft without the extra lock */
export function plainEntryOf(vault: Vault, draft: Draft): string | null {
  const kept = readable(() => readDraft(vault, draft))
  return kept && !kept.isLocked
    ? kept.entry
    : null
}

/**
 * After something was erased. `null` for a draft of one of these entries. `cleared`: the entry that lost versions. A
 * damaged one stays.
 */
export function cleanDraft(vault: Vault, draft: Draft, erased: Set<string>, cleared?: string): Draft | null {
  const kept = readable(() => readDraft(vault, draft))
  if (!kept)
    return draft
  const { entry, kind, start, sealed } = kept
  if (entry !== null && erased.has(entry))
    return null
  // Nobody can look into it without the key. The form then asks which value stays.
  const isGone = entry === cleared || !findEntry(vault, entry)
  return {
    ...draft,
    device: vault.device(),
    sealed: seal(vault, {
      ...kept,
      start: onlySaved(vault, entry, kind, start),
      sealed: isGone
        ? { changes: sealed?.changes }
        : sealed,
    } satisfies StoredDraft),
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
  /** For a form that edits an entry. Works without the key of an entry with the extra lock. */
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
        ...withoutSecrets(values, false),
      },
      changes: {},
      start: sealStart(vault, id, {
        isLocked: isLocked(entry),
        values,
        seen: seenIn(vault, entry),
      }),
    }
  },

  /** `Locked` without the key of an entry with the extra lock, whatever there is to show. */
  showInForm({ vault }: Drafting, { entry, kind, start }: Pick<FormState, 'entry' | 'kind' | 'start'>, what: SecretKey): ShownInForm {
    const saved = findEntry(vault, entry)
    const given = openStart(vault, entry, start)
    const hasLock = given.isLocked || (!!saved && isLocked(saved))
    if (hasLock)
      neededKey(vault, entry!)
    const now = saved && valuesOf(vault, saved)
    const { algorithm, digits, period } = {
      ...EMPTY,
      ...now,
    }
    return {
      text: now
        ? now[what] ?? null
        : '',
      settings: hasLock && kind === 'code'
        ? { algorithm, digits, period }
        : undefined,
      start: hasLock
        ? sealStart(vault, entry!, {
            isLocked: true,
            values: {
              // Only what the user sees now. The other one can have been changed since they saw it.
              ...now && Object.fromEntries([what, ...SETTINGS].map(key => [key, now[key]])),
              ...given.values,
            },
            seen: given.seen,
          })
        : start,
    }
  },

  /**
   * Gives the `start` that the form has from now on: without the secrets if the entry has got the extra lock, and nobody
   * has given the key. `Locked` without the key if one of them is changed.
   */
  async putDraft({ vault, number, erasure, store }: Drafting, { draft, entry, kind, changes, start }: FormState): Promise<string | null> {
    const saved = findEntry(vault, entry)
    const given = openStart(vault, entry, start)
    const now: Start = {
      isLocked: given.isLocked || (!!saved && isLocked(saved)),
      values: given.values,
      seen: given.seen,
    }
    const key = entry === null
      ? null
      : keyOf(vault, entry)
    if (!key && now.isLocked && !given.isLocked)
      now.values = withoutSecrets(given.values, true)
    await store.putDraft(number, erasure, {
      id: draft,
      device: vault.device(),
      savedAt: Date.now(),
      sealed: sealDraft(vault, {
        entry,
        kind,
        isLocked: now.isLocked,
        changes,
        start: onlySaved(vault, entry, kind, withoutSecrets(now.values, now.isLocked, changes)),
      }),
    })
    return entry !== null && now.isLocked !== given.isLocked
      ? sealStart(vault, entry, now)
      : start
  },

  async dropDraft({ number, store }: Drafting, id: string): Promise<void> {
    await store.dropDraft(number, id)
  },

  /**
   * All of them, the newest first, also those of forms that are open now. Those of an entry with the extra lock are there
   * without its key, and `openDraft` can give `Locked`.
   */
  async listDrafts({ vault, number, store }: Drafting): Promise<DraftView[]> {
    const found = await store.drafts(number)
    return found.sort((a, b) => b.savedAt - a.savedAt).map((draft) => {
      const { id, savedAt: at } = draft
      const kept = readable(() => readDraft(vault, draft))
      if (!kept) {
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
      const { entry, kind, changes, start } = kept
      return {
        id,
        kind,
        name: changes.name ?? start.name ?? '',
        isNew: entry === null,
        entry,
        at,
        opens: true,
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
    const { entry, kind, changes, start, isLocked: wasLocked } = openDraft(vault, found)
    const saved = findEntry(vault, entry)
    const hasLock = wasLocked || (!!saved && isLocked(saved))
    // It can be from before a sync brought the lock.
    if (hasLock && Object.entries(changes).some(isSecret))
      neededKey(vault, entry!)
    const now = saved
      ? valuesOf(vault, saved)
      : start
    const then = Object.fromEntries(keysOf(changes).map(key => [key, start[key] ?? null]))
    return {
      entry,
      kind,
      values: {
        ...EMPTY,
        ...withoutSecrets(now, false) as Partial<FormValues>,
      },
      changes,
      start: entry === null
        ? null
        : sealStart(vault, entry, {
            isLocked: hasLock,
            values: {
              ...now,
              ...then,
            },
            seen: saved
              ? seenIn(vault, saved)
              : NOTHING_SEEN,
          }),
    }
  },
} satisfies Record<DraftingName, unknown>

// Saving.

/**
 * See `edits` in `operations.ts`. The draft goes in the same transaction. `Locked` if a secret or another website of an
 * entry with the extra lock was changed, and its key is not there. For `gone: 'new'`, that has to be the key for all
 * entries: the new one gets the lock too.
 */
export async function saveForm(saving: Saving, form: Form): Promise<FormAnswer> {
  const { core, vault, found, store, changes: saved } = saving
  const { draft, entry, kind, changes, gone } = form
  if (!(await store.drafts(found.number)).some(({ id }) => id === draft))
    throw new VaultError('NoDraft')
  const { values: start, isLocked: wasLocked } = openStart(vault, entry, form.start)
  const before = vault.list()
  const old = findEntry(vault, entry)
  const hasLock = wasLocked || (!!old && isLocked(old))
  const isNew = entry === null || gone === 'new'
  const isInTrash = old?.inTrash != null
  if (!isNew && (!old || (isInTrash && gone !== 'restore'))) {
    return {
      type: 'entryGone',
      where: isInTrash ? 'trash' : 'erased',
    }
  }

  const now: Partial<FormValues> = old && !isNew
    ? valuesOf(vault, old)
    : EMPTY
  if (changes.recoveryCodes !== undefined)
    changes.recoveryCodes = linesOf(changes.recoveryCodes).join('\n')
  let wanted: FormChanges = changes
  if (gone === 'new') {
    // An erased secret does not come back, only what was in the form.
    wanted = {
      ...(old
        ? valuesOf(vault, old)
        : withoutSecrets(start, false) as Partial<FormValues>),
      ...changes,
    }
    if (hasLock && !lockOf(vault))
      throw new VaultError('Locked')
    if (old && SECRETS.some(key => wanted[key] === undefined))
      throw notKnown(vault, entry)
  }
  else if (!isNew) {
    // Without it, nobody can tell what is saved now. The core takes an empty text without it.
    if (hasLock && LOCKED.some(key => changes[key] !== undefined))
      neededKey(vault, entry)
    const fields = keysOf(changes)
      .filter(key => now[key] !== undefined && !isSame(key, now, start) && !isSame(key, now, changes))
      .map(key => ({ key, mine: changes[key], theirs: now[key] }) as ChangedField)
    if (fields.length) {
      return {
        type: 'changedElsewhere',
        fields,
        start: sealStart(vault, entry, {
          isLocked: hasLock,
          values: now,
          seen: seenIn(vault, old!),
        }),
      }
    }
  }
  if (isNew && !wanted.secret?.trim())
    return { type: 'wrongSecret', why: 'missing' }

  const codesBefore = wanted.recoveryCodes !== undefined && old
    ? currentCodes(vault, entry!)
    : null
  const steps = stepsOf(core, kind, wanted, now, codesBefore, () => notKnown(vault, entry))
  if ('type' in steps)
    return steps
  try {
    if (isInTrash && !isNew)
      vault.restore(old!.id)
    // All of them stay in `steps`, which is wiped.
    const [first, ...rest] = steps
    const id = isNew
      ? vault.addEntry(kind, first!)
      : old!.id
    for (const edits of isNew ? rest : steps)
      editEntry(vault, id.toHex(), edits)
    if (isNew && hasLock)
      vault.lockEntry(neededKey(vault, id.toHex()))
    // A password change cannot replace a passkey registered on the website, or its recovery codes.
    const hasOld = old?.sitePasskey || (old?.hasRecoveryCodes && (wanted.recoveryCodes === undefined || keepsCodes(wanted.recoveryCodes, codesBefore)))
    if (!isNew && !hasOld && isNewSecret(core, kind, wanted, now)) {
      tickFresh({ found, changes: saved }, [
        id.toHex(),
      ], true)
    }
    const unsealed = isNew
      ? undefined
      : await sealAfter(saving, before, [
          id.toHex(),
        ])
    const { change } = saved.drafts ?? {}
    saved.drafts = change
      ? {
          change: one => one.id === draft
            ? null
            : change(one),
        }
      : {
          drop: [draft],
        }
    return {
      type: 'saved',
      id: id.toHex(),
      ...unsealed && { unsealed },
    }
  }
  finally {
    wipe(steps)
  }
}

/**
 * The edits, in the order in which they are written. A website may have one of the copied passwords, so each
 * becomes a version before the one that stays in use. `notKnown`: for a value that is missing in `now`, and needed.
 */
function stepsOf(core: Core, kind: EntryType, wanted: FormChanges, now: Partial<FormValues>, codesBefore: RevealedVersion['recoveryCodes'], notKnown: () => VaultError): Edit[][] | Extract<FormAnswer, { type: 'wrongSecret' }> {
  const copied = kind === 'password'
    ? wanted.copied ?? []
    : []
  const changed = keysOf(wanted).filter(key => !isSame(key, wanted, now))
  const { algorithm, digits, period } = EMPTY
  const value = {
    // The form shows these for a setup key that does not open, and gives only what is different.
    ...notKnown().code === 'Damaged' && { algorithm, digits, period },
    ...now,
    ...wanted,
  } as FormValues
  function need(...keys: (keyof FormValues)[]): void {
    if (keys.some(key => value[key] === undefined))
      throw notKnown()
  }
  const edits: Edit[] = []

  if (kind === 'code') {
    if (([
      'secret',
      'algorithm',
      'digits',
      'period',
    ] as const).some(key => changed.includes(key))) {
      need('secret', 'algorithm', 'digits', 'period')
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
    need('secret')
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
      case 'recoveryCodes':
        edits.push({
          type: 'siteRecoveryCodes',
          codes: recoveryCodesOf(value.recoveryCodes, codesBefore),
        })
        break
      case 'websites':
        edits.push(...websiteEdits(value.websites, now.websites!))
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
    if (['CoreStopped', 'OutOfMemory'].includes(codeOf(error)))
      throw error
    return null
  }
}
