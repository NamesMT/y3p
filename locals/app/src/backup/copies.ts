import type { ComparePick, DifferenceView, DifferentFieldView, EarlierCopyView, SecretPlace, Shown } from '@local/ui'
import type { Bytes, Difference, DifferentField, EntrySummary, OtherCopy, Vault } from '@y3p/core'
import type { Store } from '../store/save'
import type { Contents } from '../vault/entries'
import type { Saving } from '../vault/operations'
import { contentsOf, entryView } from '../vault/entries'
import { codeOf, VaultError } from '../vault/protocol'

/** A backup file, or the id of an earlier copy. */
export type Source = Blob | string

export interface Comparison {
  at: number | null
  needsNewerVersion: boolean
  /** It can have something that `differences` lacks. */
  hasUnknown: boolean
  differences: DifferenceView[]
  /** All that is in a file, for opening it as a separate vault. `null` for an earlier copy. */
  contents: Contents | null
  /** Field keys are positions in this comparison only. */
  save: string
}

export async function fileBytes(file: Blob): Promise<Bytes> {
  if (file.size > 16 * 1024 ** 2)
    throw new VaultError('TooLarge')
  return new Uint8Array(await file.arrayBuffer())
}

async function withCopy<T>({ vault, found, store }: Saving, source: Source, save: string | null, run: (copy: OtherCopy, differences: Difference[], compared: string) => T): Promise<T> {
  const file = typeof source === 'string'
    ? (await store.copies(found.number)).find(copy => copy.id === source)?.file
    : await fileBytes(source)
  if (!file)
    throw new VaultError('NotFound')
  // Both files must still be the ones the user saw when choosing fields by position.
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', file))
  const compared = `${found.save.id}-${digest.toHex()}`
  if (save !== null && save !== compared)
    throw new VaultError('Changed')
  const copy = vault.openCopy(file)
  try {
    return run(copy, vault.compare(copy), compared)
  }
  finally {
    copy.wipe()
  }
}

function fieldOf({ field }: DifferentField): DifferentFieldView['field'] {
  switch (field.type) {
    case 'secret': return field.field
    case 'iconHue': return 'hue'
    case 'tokenExpiry': return 'expiresOn'
    default: return field.type
  }
}

function differenceView({ id, here, there, fields, canTake }: Difference, current: Map<string, EntrySummary>, devices: Map<string, string>): DifferenceView {
  const now = current.get(id.toHex())
  const kinds = fields.map(fieldOf)
  const next = new Map<string, number>()
  const groups = Object.groupBy(kinds, kind => kind)
  return {
    id: id.toHex(),
    here,
    there: entryView(there, devices),
    now: now
      ? entryView(now, devices)
      : null,
    canTake,
    fields: fields.map(({ field, inHistory }, i) => {
      const kind = kinds[i]!
      const number = (next.get(kind) ?? 0) + 1
      next.set(kind, number)
      return {
        key: String(i),
        field: kind,
        number: groups[kind]!.length === 1
          ? 0
          : number,
        ...field.type === 'website' && { address: field.address },
        inHistory: inHistory !== null,
        // Only the time of the whole entry is known.
        thereAt: null,
        hereAt: null,
      }
    }),
  }
}

function find(differences: Difference[], id: string): Difference {
  const found = differences.find(entry => entry.id.toHex() === id)
  if (!found)
    throw new VaultError('Changed')
  return found
}

function fieldAt({ fields }: Difference, key: string): DifferentField {
  const field = fields[Number(key)]
  if (!field)
    throw new VaultError('Changed')
  return field
}

export const copies = {
  async earlierCopies({ found, store }: Saving): Promise<EarlierCopyView[]> {
    return (await store.copies(found.number)).map(({ id, before, savedAt, file }) => ({
      id,
      before,
      savedAt,
      readable: file !== null,
    }))
  },

  async compare(saving: Saving, source: Source): Promise<Comparison> {
    return await withCopy(saving, source, null, (copy, differences, save) => {
      const current = new Map(saving.vault.list().map(entry => [
        entry.id.toHex(),
        entry,
      ]))
      const devices = new Map(saving.vault.devices().map(device => [
        device.id.toHex(),
        device.name,
      ]))
      const date = copy.dateMs()
      return {
        save,
        at: date === null
          ? null
          : Number(date),
        needsNewerVersion: copy.needsNewerVersion(),
        hasUnknown: copy.hasUnknownOutsideEntries(),
        differences: differences.map(entry => differenceView(entry, current, devices)),
        contents: typeof source === 'string'
          ? null
          : contentsOf(copy),
      }
    })
  },

  async revealCopy(saving: Saving, source: Source, save: string, { id, key, side }: SecretPlace): Promise<Shown> {
    return await withCopy(saving, source, save, (copy, differences) => {
      const entry = find(differences, id)
      const { field, version } = fieldAt(entry, key)
      if (field.type !== 'secret' || !version)
        throw new VaultError('NotFound')
      const secret = side === 'here'
        ? saving.vault.reveal(entry.id, field.field).find(value => value.current)
        : copy.reveal(entry.id, field.field).find(({ stamp }) => stamp.tick === version.tick && stamp.device.toHex() === version.device.toHex())
      return {
        text: secret?.value ?? '',
        otp: secret?.otp,
      }
    })
  },

  async bringBack(saving: Saving, source: Source, save: string, picks: ComparePick[]): Promise<void> {
    await withCopy(saving, source, save, (copy, differences) => {
      saving.changes.before = 'restore'
      if (typeof source === 'string')
        saving.changes.source = source
      saving.vault.bringBack(copy, picks.map(({ id, keys }) => {
        const entry = find(differences, id)
        return { id: entry.id, fields: keys?.map(key => fieldAt(entry, key)) ?? null }
      }))
    })
  },
}

/** All files left on this device must have the slots of the chosen vault. */
export async function rewriteCopies(vault: Vault, store: Store, number: number, replaced: Bytes | null) {
  let deleted = 0
  function rewrite(file: Bytes | null): Bytes | null {
    if (file) {
      try {
        return vault.rewriteCopy(file)
      }
      catch (error) {
        if (![
          'Damaged',
          'UnknownFormat',
          'NeedsNewerVersion',
          'WrongPlace',
          'TooLarge',
        ].includes(codeOf(error))) {
          throw error
        }
      }
    }
    deleted++
    return null
  }
  const copies = (await store.copies(number)).map(({ id, file }) => ({
    id,
    file: rewrite(file),
  }))
  const changes = { copies, replaced: replaced && rewrite(replaced), bothCopies: true }
  return { changes, deleted }
}
