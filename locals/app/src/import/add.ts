import type { ImportRow } from '@local/ui'
import type { Edit, ErrorCode, HistoryField, NewEntry, OtpInfo, RevealedVersion, Vault } from '@y3p/core'
import type { Saving } from '../vault/operations'

import { revealSome } from '../vault/locks'
import { VaultError } from '../vault/protocol'
import { toBase32 } from './join'

// What the vault worker does for an import: see `operations.ts`. The page's side is in `review.ts`.

/** From how many entries on the state from before stays as an earlier copy for 30 days. */
const LARGE = 10
/** That of the core for a vault after an import */
const MAX_BYTES = 3 * 1024 * 1024

/** With versions that are not in use, the oldest first for each type of edit */
export interface ImportEntry extends NewEntry {
  earlier?: readonly Edit[]
}

/** What the vault says about one entry that was read. Nothing in it is a secret. */
export interface Looked extends Pick<ImportRow, 'already' | 'withEntry' | 'differs'> {
  /** Of the entry in the vault. */
  id: string | null
  inTrash: boolean
  /** Why it cannot be added. */
  error: ErrorCode | null
}

/** In their order, with whether they were used */
type Codes = { text: string, used: boolean }[]

export interface Values {
  name: string
  account: string | null
  /** The bytes of the entry itself, so that they can be wiped. The page never makes a text of them. */
  notes: Uint8Array | null
  websites: string[]
  expiry: bigint | null
  recoveryCodes: Codes
}

// A mark at the start of a text belongs to it, as in the core.
const decoder = new TextDecoder('utf-8', { ignoreBOM: true })
const textOf = (notes: Uint8Array | null) => notes && decoder.decode(notes)
function codesIn({ codes }: Extract<Edit, { type: 'siteRecoveryCodes' }>): Codes {
  return codes.map(({ text, used }) => ({
    text: textOf(text)!,
    used,
  }))
}

/** Whether one of these, or a mark of one, would be lost. */
function lacks(held: Codes | null | undefined, codes: Codes): boolean {
  return codes.length > 0
    && (held?.length !== codes.length || codes.some(({ text, used }, at) => text !== held[at]!.text || (used && !held[at]!.used)))
}

export function valuesOf({ edits }: NewEntry): Values {
  const values: Values = {
    name: '',
    account: null,
    notes: null,
    websites: [],
    expiry: null,
    recoveryCodes: [],
  }
  for (const edit of edits) {
    switch (edit.type) {
      case 'name':
      case 'account':
        Object.assign(values, { [edit.type]: edit.value })
        break
      case 'notes':
        values.notes = edit.value
        break
      case 'tokenExpiry':
        values.expiry = edit.value
        break
      case 'siteRecoveryCodes':
        values.recoveryCodes = codesIn(edit)
        break
      case 'addWebsite':
        values.websites.push(edit.address)
    }
  }
  return values
}

/** Whether the vault lacks one that the file has, or nobody can tell without a key. An empty one is no loss. */
function lacksEarlier(vault: Vault, id: string, earlier: readonly Edit[]): boolean {
  const held = new Set<string>()
  for (const field of new Set(earlier.map(({ type }) => type as HistoryField)))
    revealSome(vault, id, field).forEach(({ value, otp }) => held.add(versionKey(field, value, otp)))
  return earlier.some((edit) => {
    if (edit.type === 'siteRecoveryCodes')
      return edit.codes.length > 0 && revealSome(vault, id, edit.type).every(({ recoveryCodes }) => lacks(recoveryCodes, codesIn(edit)))
    if (edit.type === 'otp')
      return !held.has(versionKey('otp', toBase32(edit.secret), edit))
    const { type, value } = edit as { type: HistoryField, value: Uint8Array }
    return value.length > 0 && !held.has(versionKey(type, textOf(value)!, null))
  })
}
function versionKey(field: HistoryField, value: string, otp: OtpInfo | null): string {
  return JSON.stringify([
    field,
    value,
    otp && [otp.algorithm, otp.digits, otp.period],
  ])
}

/** What is in use. Not if it needs a key that is not there. */
function readable(vault: Vault, id: string, field: HistoryField): RevealedVersion | undefined {
  return revealSome(vault, id, field).find(({ current, locked }) => current && !locked)
}

/** What would stay behind if only the other one is kept. The list says the name in any case. */
function differences(entry: NewEntry, other: Omit<Values, 'notes'> & { notes: string | null }): ImportRow['differs'] {
  const { account, notes, websites, expiry, recoveryCodes } = valuesOf(entry)
  const differs: ImportRow['differs'] = []
  if (account !== null && account !== other.account)
    differs.push('account')
  if (notes !== null && textOf(notes) !== other.notes)
    differs.push('notes')
  if (websites.some(address => !other.websites.includes(address)))
    differs.push('websites')
  if (expiry !== null && expiry !== other.expiry)
    differs.push('expiry')
  if (lacks(other.recoveryCodes, recoveryCodes))
    differs.push('recoveryCodes')
  return differs
}

/** Changes nothing. In the order of the entries. */
export function lookFor(vault: Vault, entries: ImportEntry[]): Looked[] {
  const held = new Map(vault.list().map(entry => [
    entry.id.toHex(),
    entry,
  ]))
  return vault.lookFor(entries).map((found, index): Looked => {
    const looked: Looked = {
      already: found.type,
      id: null,
      withEntry: null,
      inTrash: false,
      differs: [],
      error: null,
    }
    const { earlier = [] } = entries[index]!
    switch (found.type) {
      case 'no':
        return looked
      case 'invalid':
        return { ...looked, error: found.error }
      case 'repeated': {
        const first = valuesOf(entries[found.index]!)
        return {
          ...looked,
          withEntry: first.name,
          differs: [
            ...differences(entries[index]!, {
              ...first,
              notes: textOf(first.notes),
            }),
            // Not compared: two of one file with versions of their own are rare.
            ...earlier.length
              ? ['earlier' as const]
              : [],
          ],
        }
      }
      default: {
        const id = found.id.toHex()
        const { name, account, websites, inTrash, tokenExpiry } = held.get(id)!
        return {
          ...looked,
          id,
          withEntry: name,
          inTrash: inTrash !== null,
          // One with another secret is an entry of its own.
          differs: found.type === 'same'
            ? [
                ...differences(entries[index]!, {
                  name,
                  account,
                  notes: readable(vault, id, 'notes')?.value ?? null,
                  websites: websites.map(({ address }) => address),
                  expiry: tokenExpiry,
                  recoveryCodes: readable(vault, id, 'siteRecoveryCodes')?.recoveryCodes ?? [],
                }),
                ...lacksEarlier(vault, id, earlier)
                  ? ['earlier' as const]
                  : [],
              ]
            : [],
        }
      }
    }
  })
}

/** An entry takes one value of a field at a time. So the oldest come first, and what is in use at the end. */
function stepsOf({ edits, earlier = [] }: ImportEntry): Edit[][] {
  const steps = [
    [...edits],
  ]
  for (const type of new Set(earlier.map(({ type }) => type))) {
    const now = edits.find(edit => edit.type === type)
    const versions = earlier.filter(edit => edit.type === type)
    if (now) {
      versions.push(now)
    }
    else if (type === 'siteRecoveryCodes') {
      versions.push({ type, codes: [] })
    }
    // An empty text is a version too. A code cannot be empty.
    else if (type === 'password' || type === 'token' || type === 'notes') {
      versions.push({
        type,
        value: new Uint8Array(),
      })
    }
    steps[0] = steps[0]!.filter(edit => edit.type !== type)
    versions.forEach((version, at) => (steps[at] ??= []).push(version))
  }
  return steps
}

/** All of them or none. */
export function addEntries({ vault, changes }: Saving, entries: ImportEntry[]): void {
  const steps = entries.map(stepsOf)
  const ids = vault.addEntries(steps.map(([edits], at) => ({ kind: entries[at]!.kind, edits: edits! })))
  steps.forEach(([, ...later], at) => later.forEach(edits => vault.edit(ids[at]!, edits)))
  // The core checks this too, but only for `addEntries`: with more, the vault could not be synced.
  if (vault.list().reduce((sum, { size }) => sum + size, 0) > MAX_BYTES)
    throw new VaultError('TooLarge')
  if (entries.length >= LARGE)
    changes.before = 'import'
}
