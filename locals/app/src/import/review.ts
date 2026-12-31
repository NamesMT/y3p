import type { ImportReason, ImportRow } from '@local/ui'
import type { Found, Item, Lack, Refused } from '@y3p/import'
import type { Vaults } from '../vault/client'
import type { ImportEntry, Looked } from './add'
import { hueOf } from '@local/ui'
import { toNewEntry } from '@y3p/import'
import { untilLocked } from '../vault/locked'
import { VaultError, wipe } from '../vault/protocol'
import { valuesOf } from './add'
import { placesOf } from './parts'

/**
 * What was read, on its way into a vault. The secrets stay in here, and are wiped when they are added, when the
 * user gives up and when the vault locks. After that, and while something is being added, every call throws
 * `NoDraft`. The other errors are those of `Vaults.run`.
 */
export interface Review {
  /** The list as the vault is now. Also after `NotKnown`: then what was saved is `same`, and not chosen. */
  look: () => Promise<ImportRow[]>
  /** Takes the entry that this row is the same as out of the trash. `look` follows. */
  restore: (index: number) => Promise<void>
  /** The `index` of each chosen row. All of them are saved in one change, or none. */
  add: (chosen: readonly number[]) => Promise<void>
  giveUp: () => void
}

interface Prepared {
  passkey: ImportRow['passkey']
  entry: ImportEntry
  trashed: boolean
  archived: boolean
  lostVersions: number
  lacks: Lack[]
  leftOut: string[]
}

/** `found` belongs to this now, with its bytes. `reasonOf` is for a page that knows more about the file. */
export function review(
  vaults: Pick<Vaults, 'views' | 'run'>,
  number: number,
  found: Found,
  reasonOf = ({ reason }: Refused): ImportReason => reason,
): Review {
  const places = placesOf(found).map(place => 'reason' in place
    ? place
    : prepare(place))
  let ready: Map<number, Prepared> | null = new Map(places.flatMap((place, index) => 'entry' in place
    ? [
        [index, place],
      ]
    : []))
  const inVault = new Map<number, string>()

  const stop = untilLocked(vaults, number)
  const end = () => {
    ready = null
    wipe(found)
  }
  if (stop.signal.aborted)
    end()
  stop.signal.addEventListener('abort', end)

  function theReady(): Map<number, Prepared> {
    if (!ready)
      throw new VaultError('NoDraft')
    return ready
  }

  /** `run` wipes what it gets, and another try needs them again. */
  const copyOf = (prepared: Iterable<Prepared>) => structuredClone(Array.from(prepared, ({ entry }) => entry))

  return {
    async look() {
      const given = theReady()
      const looked = await vaults.run(number, 'lookFor', copyOf(given.values()))
      const lookedAt = new Map([
        ...given.keys(),
      ].map((index, at) => [index, looked[at]!]))
      inVault.clear()
      lookedAt.forEach(({ id }, index) => id && inVault.set(index, id))
      return places.map((place, index) => 'entry' in place
        ? rowOf(index, place, lookedAt.get(index)!)
        : refusedRow(index, place, reasonOf(place)))
    },

    async restore(index) {
      theReady()
      await vaults.run(number, 'restore', [
        inVault.get(index)!,
      ])
    },

    async add(chosen) {
      const given = theReady()
      // So a second click adds nothing.
      ready = null
      try {
        await vaults.run(number, 'addEntries', copyOf(chosen.map(index => given.get(index)!)))
      }
      catch (error) {
        if (!stop.signal.aborted)
          ready = given
        throw error
      }
      stop.abort()
    },

    giveUp: () => stop.abort(),
  }
}

/** With the colour that a new entry gets from its name. */
function prepare(item: Item): Prepared {
  const { entry: read, leftOut, earlier } = toNewEntry(item)
  const entry = { ...read, earlier }
  const { name } = valuesOf(entry)
  return {
    // Our own export says which colour it has, or that it has none.
    entry: name.trim() && !item.extra?.look
      ? {
          ...entry,
          edits: [
            ...entry.edits,
            {
              type: 'iconHue',
              value: hueOf(name),
            },
          ],
        }
      : entry,
    passkey: item.extra?.passkey
      ? 'password' in item
        ? 'withPassword'
        : 'only'
      : undefined,
    leftOut,
    trashed: item.extra?.inTrash ?? false,
    archived: item.extra?.archived ?? false,
    lostVersions: item.extra?.leftOut ?? 0,
    lacks: item.extra?.lacks ?? [],
  }
}

function rowOf(index: number, { entry, passkey, leftOut, trashed, archived, lostVersions, lacks }: Prepared, { already, withEntry, inTrash, differs, error }: Looked): ImportRow {
  const { name, account, websites } = valuesOf(entry)
  return {
    index,
    name,
    account,
    already,
    withEntry,
    inTrash,
    chosen: !trashed && !archived && (already === 'no' || already === 'sameName'),
    reason: error && (error === 'TooLarge'
      ? 'tooLong'
      : 'unreadable'),
    websites,
    differs,
    leftOut,
    ...(trashed && { trashed }),
    ...(archived && { archived }),
    ...(entry.kind !== 'code' && { kind: entry.kind }),
    ...(passkey && { passkey }),
    ...(lostVersions && { lostVersions }),
    ...(lacks.length && { lacks }),
  }
}

function refusedRow(index: number, { name }: Refused, reason: ImportReason): ImportRow {
  return {
    index,
    name: name
      ? new TextDecoder().decode(name)
      : '',
    account: null,
    already: 'invalid',
    withEntry: null,
    chosen: false,
    reason,
    websites: [],
    differs: [],
    leftOut: [],
  }
}
