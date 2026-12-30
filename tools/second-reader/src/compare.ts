// merging.md, section 12: comparing with another copy, bringing values back, and what a backup lacks.

import type { CborMap, Value } from './cbor.ts'
import type { Item, Version } from './fields.ts'
import type { List, Stamp } from './shapes.ts'
import type { Vault } from './vault.ts'
import { equal, hex } from './bytes.ts'
import { compareValues, decode, encode } from './cbor.ts'
import { greatestTick, nextTick, noteTime } from './clock.ts'
import { canHave, isHistory, putEntry, putField, putWebsite, restored, versionsOf, writeVersion } from './edit.ts'
import { check, VaultError } from './errors.ts'
import { compareStamps, covers, coversList, joinLists, readHistory } from './fields.ts'
import { bytes, list, must, sorted } from './shapes.ts'
import { checkSize, checkTakesEdits, copyOf, devicesOf, entriesOf, erasedOf, included, isInTrash, lookUp, recordOf } from './vault.ts'

const WEBSITES = 10n
const MAX_VERSIONS = 11
const MAX_WRITES = 10

export type Here = 'live' | 'trash' | 'erased' | 'missing'

/** What can be taken of an entry. */
export type Difference
  = | { field: bigint, value: Value }
    | { address: string, value: Value }
    /** One version of a history. `earlier`: the stamp of the version here with that value. */
    | { field: bigint, version: Stamp, value: Value, isCurrent: boolean, earlier?: Stamp }

export interface Compared {
  id: Uint8Array
  here: Here
  isTrashedInCopy: boolean
  canBeTaken: boolean
  differences: Difference[]
}

/** Shared contents, the key that opened them, and whether the copy was written by a newer version. */
export interface Copy {
  vaultId: Uint8Array
  vaultKey: Uint8Array
  shared: CborMap
  needsNewer: boolean
}

const entryAt = (shared: CborMap, id: Uint8Array): CborMap | undefined => lookUp(entriesOf(shared), id)

function whereIs(here: CborMap, id: Uint8Array): Here {
  const entry = entryAt(here, id)
  if (entry) {
    return isInTrash(entry)
      ? 'trash'
      : 'live'
  }
  return lookUp(erasedOf(here), id) !== undefined
    ? 'erased'
    : 'missing'
}

const isEmpty = (value: Value | undefined): boolean => value === undefined || value === null || value === ''
function isSame(a: Value | undefined, b: Value | undefined): boolean {
  return isEmpty(a)
    ? isEmpty(b)
    : !isEmpty(b) && compareValues(a!, b!) === 0
}

const singleOf = (record: CborMap, field: bigint): Value | undefined => (record.get(field) as Value[] | undefined)?.[2]
function websitesOf(record: CborMap): Map<string, Value> {
  return new Map(
    (((record.get(WEBSITES) as Value[] | undefined)?.[1] ?? []) as Item[])
      .filter(([, , value]) => value !== null)
      .map(([key, , value]) => [key as string, value]),
  )
}

/** The versions of a history that nothing replaced, and the current one. */
function openVersions(record: CborMap, field: bigint): Version[] {
  const history = record.get(field)
  if (history === undefined)
    return []
  const { open } = readHistory(history)
  const current = versionsOf(record, field).at(-1)
  return versionsOf(record, field).filter(version => version === current || open.includes(version))
}

/** What the copy has in a history that is not in use here. */
function historyDifferences(here: CborMap, copy: CborMap, field: bigint, onlyLost: boolean): Difference[] {
  const versions = versionsOf(here, field)
  const current = versionsOf(copy, field).at(-1)
  // One value that would be lost brings the whole secret into the comparison.
  let wouldLose = false
  const newestWith = (value: Value): Version | undefined => versions.findLast(([, other]) => compareValues(value, other) === 0)
  const seen: Value[] = []
  const found: Difference[] = []
  for (const version of openVersions(copy, field).reverse()) {
    const [stamp, value] = version
    if (isEmpty(value) || seen.some(other => isSame(other, value)))
      continue
    seen.push(value)
    const isCurrent = version === current
    const earlier = newestWith(value)?.[0]
    wouldLose ||= earlier === undefined
    const differs = isCurrent
      ? !isSame(value, versions.at(-1)?.[1])
      : earlier === undefined
    if (differs) {
      found.push({
        field,
        version: stamp,
        value,
        isCurrent,
        earlier,
      })
    }
  }
  return onlyLost && !wouldLose
    ? []
    : found.reverse()
}

function differencesOf(here: CborMap, copy: CborMap): Difference[] {
  const differences: Difference[] = []
  for (const field of [1n, 2n, 3n, 4n, 5n, 6n, 7n, 8n, 9n]) {
    if (isHistory(field)) {
      differences.push(...historyDifferences(here, copy, field, false))
      continue
    }
    const value = singleOf(copy, field)
    const isSkipped = field === 1n && isEmpty(value)
    if (!isSkipped && !isSame(value, singleOf(here, field)))
      differences.push({ field, value: value ?? null })
  }
  const [mine, theirs] = [
    websitesOf(here),
    websitesOf(copy),
  ]
  const addresses = [
    ...new Set([
      ...mine.keys(),
      ...theirs.keys(),
    ]),
  ].sort(compareValues)
  for (const address of addresses) {
    if (mine.get(address) !== theirs.get(address))
      differences.push({ address, value: theirs.get(address) ?? null })
  }
  return differences
}

const isKnownType = (type: Value | undefined): boolean => type === 1n || type === 2n || type === 3n

export function hasOnlyItsFields(entry: CborMap): boolean {
  const type = entry.get(1n) as bigint
  return isKnownType(type) && [
    ...recordOf(entry).keys(),
  ].every(field => canHave(type, field))
}

const unknownFields = (record: CborMap): [bigint, Value][] => [...record].filter(([field]) => field < 1n || field > 10n)

/** Whether the copy has a type or an unknown field with another value than here. */
function hasOtherParts(here: CborMap, copy: CborMap): boolean {
  return here.get(1n) !== copy.get(1n)
    || unknownFields(recordOf(copy)).some(([field]) => isOtherUnknown(field, recordOf(here), recordOf(copy)))
}

function isOtherUnknown(number: bigint, here: CborMap, copy: CborMap): boolean {
  const [theirs, mine] = [
    copy.get(number),
    here.get(number),
  ] as [Value[], Value[] | undefined]
  if (mine && mine[0] !== theirs[0])
    return true
  switch (theirs[0]) {
    case 0n:
      return !isSame(theirs[2], mine?.[2])
    case 1n:
      return historyDifferences(here, copy, number, false).length > 0
    case 3n: {
      const items = (mine?.[1] ?? []) as Item[]
      return (theirs[1] as Item[]).some(([key, , value]) =>
        !isSame(value, items.find(([other]) => compareValues(other, key) === 0)?.[2]))
    }
    default:
      return !mine || compareValues(theirs, mine) !== 0
  }
}

export function compareWith(vault: Pick<Vault, 'shared'>, copy: Copy): Compared[] {
  return entriesOf(copy.shared).flatMap(([id, theirs]): Compared[] => {
    const mine = entryAt(vault.shared, id)
    const here = whereIs(vault.shared, id)
    const isTrashedInCopy = isInTrash(theirs)
    let differences: Difference[] = []
    if (mine && isTrashedInCopy) {
      differences = [5n, 6n, 7n, 8n].flatMap(field => historyDifferences(recordOf(mine), recordOf(theirs), field, true))
      if (differences.length === 0)
        return []
    }
    else if (mine) {
      differences = differencesOf(recordOf(mine), recordOf(theirs))
      if (here === 'live' && differences.length === 0 && !hasOtherParts(mine, theirs))
        return []
    }
    const canBeTaken = !copy.needsNewer && hasOnlyItsFields(theirs) && (!mine
      || (mine.get(1n) === theirs.get(1n) && unknownFields(recordOf(mine)).length === 0))
    return [
      {
        id,
        here,
        isTrashedInCopy,
        canBeTaken,
        differences,
      },
    ]
  })
}

export type FieldPick = { field: bigint, version?: Stamp } | { address: string }
/** The picked fields, or `null` for the whole entry. */
export interface Picked {
  id: Uint8Array
  fields: FieldPick[] | null
}

function nameOf(pick: FieldPick | Difference): string {
  return 'address' in pick
    ? `10 ${pick.address}`
    : `${pick.field} ${'version' in pick && pick.version
      ? hex(encode(pick.version))
      : ''}`
}

interface Plan {
  compared: Compared
  isWhole: boolean
  writes: Write[]
}

/** A value to write. `version`: its stamp in the copy, if it is a version from there. */
type Write = { address: string, value: Value } | { field: bigint, value: Value, version?: Stamp }

/** One more write of the value that ends up in use, for a whole entry, if it is not the last one anyway. */
function lastWrite(here: CborMap, copy: CborMap, field: bigint, writes: Write[]): Write[] {
  const [theirs, mine] = [
    versionsOf(copy, field).at(-1),
    versionsOf(here, field).at(-1),
  ]
  const wanted: Write | undefined = mine && !isEmpty(mine[1]) && isEmpty(theirs?.[1])
    ? { field, value: mine[1] }
    : theirs && { field, value: theirs[1], version: theirs[0] }
  const last = writes.at(-1)
  return !last || !wanted || compareValues(last.value, wanted.value) === 0
    ? []
    : [wanted]
}

export function bringBack(vault: Vault, copy: Copy, picks: Picked[]): Vault {
  checkTakesEdits(vault) // 1
  const isSameVault = equal(vault.vaultId, copy.vaultId) && equal(vault.vaultKey, copy.vaultKey)
  const listed = compareWith(vault, copy)
  const found = picks.map(({ id }) => listed.find(other => equal(other.id, id)))
  check(found.every(one => one !== undefined), 'NotFound') // 2
  check(found.every(one => one!.canBeTaken), 'NotAllowedForType') // 3
  const plans = picks.map(({ fields }, i): Plan => {
    const compared = found[i]!
    const writes = (fields ?? []).map((pick) => {
      const difference = compared.differences.find(other => nameOf(other) === nameOf(pick))
      check(difference !== undefined, 'NotFound') // 4
      return difference
    })
    return {
      compared,
      isWhole: fields === null,
      writes: fields ? writes : compared.differences,
    }
  })
  check(picks.length > 0 && new Set(picks.map(({ id }) => hex(id))).size === picks.length, 'InvalidValue') // 5
  for (const { fields } of picks) {
    const names = (fields ?? []).map(nameOf)
    check(new Set(names).size === names.length, 'InvalidValue')
  }
  check(plans.every(({ compared, isWhole, writes }) => isWhole || writes.length > 0 || compared.here === 'trash'), 'InvalidValue')

  const inOrder = plans.map((plan) => {
    const mine = entryAt(vault.shared, plan.compared.id)
    return mine
      ? {
          ...plan,
          writes: inWriteOrder(plan, recordOf(mine), recordOf(entryAt(copy.shared, plan.compared.id)!)),
        }
      : plan
  })
  const counts = new Map<string, number>() // 6
  for (const { compared, writes } of inOrder) {
    for (const write of writes) {
      if ('field' in write && isHistory(write.field)) {
        const key = `${hex(compared.id)} ${write.field}`
        counts.set(key, (counts.get(key) ?? 0) + 1)
      }
    }
  }
  check([
    ...counts.values(),
  ].every(count => count <= MAX_WRITES), 'TooLarge')

  const result = copyOf(vault)
  if (isSameVault && greatestTick(copy.shared) > (result.notes.get(3n) as bigint))
    result.notes.set(3n, greatestTick(copy.shared))
  // What nobody had replaced before this edit stays.
  const openBefore = new Map<string, Stamp[]>()
  for (const { compared, writes } of inOrder) {
    const theirs = entryAt(copy.shared, compared.id)!
    if (compared.here === 'erased' || compared.here === 'missing') {
      const entry = copyEntry(result, theirs, { withNulls: true, seesSource: isSameVault })
      // No value: only a new edit keeps it out of the erased list.
      putEntry(result, compared.id, compared.here === 'erased' && !included(entry).length
        ? restored(result, entry)
        : entry)
      continue
    }
    const { id } = compared
    let entry = entryAt(result.shared, id)!
    if (isInTrash(entry))
      entry = restored(result, entry)
    for (const write of writes) {
      const stamp: Stamp = [
        nextTick(result.notes, result.clock),
        result.deviceId,
      ]
      if ('address' in write) {
        entry = putWebsite(entry, write.address, stamp, write.value)
      }
      else if (isHistory(write.field)) {
        const old = recordOf(entry).get(write.field)
        const key = `${hex(id)} ${write.field}`
        if (!openBefore.has(key)) {
          openBefore.set(key, old
            ? readHistory(old).open.map(([at]) => at)
            : [])
        }
        const alsoSeen = isSameVault && write.version
          ? [write.version]
          : []
        entry = putField(entry, write.field, writeVersion(old, stamp, write.value, openBefore.get(key), alsoSeen), stamp)
      }
      else {
        entry = putField(entry, write.field, [0n, stamp, write.value], stamp)
      }
    }
    putEntry(result, id, entry)
  }
  noteTime(result.notes, result.clock)
  checkSize(result) // 8
  return result
}

/** Ascending field number, then address, then stamp in the copy. A whole entry can need one more write for each history. */
function inWriteOrder({ isWhole, writes }: Plan, here: CborMap, copy: CborMap): Write[] {
  const fieldOf = (write: Write): bigint => 'address' in write
    ? WEBSITES
    : write.field
  const sortedWrites = [...writes].sort((a, b) => {
    if ('address' in a && 'address' in b)
      return compareValues(a.address, b.address)
    if ('version' in a && 'version' in b && a.field === b.field)
      return compareStamps(a.version!, b.version!)
    return Number(fieldOf(a) - fieldOf(b))
  })
  if (!isWhole)
    return sortedWrites
  return [
    ...new Set(sortedWrites.map(fieldOf)),
  ].flatMap((field) => {
    const own = sortedWrites.filter(write => fieldOf(write) === field)
    return isHistory(field)
      ? own.concat(lastWrite(here, copy, field, own))
      : own
  })
}

/** The versions of a history that go along to a new entry, in ascending order of their stamps. */
function versionsToCopy(field: Value): Version[] {
  const versions = (field as [bigint, List, Version[]])[2]
  const { open } = readHistory(field)
  const newestFirst = versions.toReversed()
  // The current one can be in the seen list of an earlier one.
  const isFirst = (version: Version): boolean => version === newestFirst[0] || open.includes(version)
  const first = newestFirst.filter(isFirst)
  const rest = newestFirst.filter(version => !isFirst(version))
  const kept = first.concat(rest).slice(0, MAX_VERSIONS)
  return versions.filter(version => kept.includes(version))
}

/** A new entry with the values of another one, a new tick for each. */
export function copyEntry(target: Vault, source: CborMap, { withNulls, seesSource }: { withNulls: boolean, seesSource: boolean }): CborMap {
  let entry: CborMap = new Map<bigint, Value>([
    [
      1n,
      source.get(1n)!,
    ],
    [2n, []],
    [
      3n,
      new Map(),
    ],
  ])
  const stampNow = (): Stamp => [
    nextTick(target.notes, target.clock),
    target.deviceId,
  ]
  const record = recordOf(source)
  for (const field of [
    ...record.keys(),
  ].sort((a, b) => Number(a - b))) {
    const value = record.get(field)!
    if (isHistory(field)) {
      for (const [at, version] of versionsToCopy(value)) {
        const stamp = stampNow()
        entry = putField(entry, field, writeVersion(recordOf(entry).get(field), stamp, version, undefined, seesSource
          ? [at]
          : []), stamp)
      }
    }
    else if (field === WEBSITES) {
      for (const [address, , covered] of (value as [bigint, Item[]])[1]) {
        if (withNulls || covered !== null)
          entry = putWebsite(entry, address as string, stampNow(), covered)
      }
    }
    else {
      const single = (value as Value[])[2]!
      if (withNulls || single !== null) {
        const stamp = stampNow()
        entry = putField(entry, field, [0n, stamp, single], stamp)
      }
    }
  }
  return entry
}

/** format.md, section 10: something outside of the entries that this version does not know. */
export function hasUnknownOutsideEntries(shared: CborMap): boolean {
  const settings = shared.get(1n) as CborMap
  const collections = [...shared].filter(([key]) => key >= 16n)
  return [
    ...settings.keys(),
  ].some(field => field !== 1n && field !== 3n)
  || devicesOf(shared).some(([, record]) => [
    ...record.keys(),
  ].some(field => field < 1n || field > 4n))
  || collections.some(([, records]) => (records as Value[]).length > 0)
}

// What a backup lacks

export function markOf(shared: CborMap): Value {
  const lists = [
    ...entriesOf(shared).map(([, entry]) => included(entry)),
    ...erasedOf(shared).map(([, list]) => list),
  ]
  const ids = entriesOf(shared).filter(([, entry]) => !isInTrash(entry)).map(([id]) => id)
  return [
    1n,
    lists.reduce(joinLists, []),
    ids,
  ]
}

export function readMark(cbor: Uint8Array): { list: List, ids: Uint8Array[] } {
  try {
    const mark = decode(cbor)
    if (Array.isArray(mark) && typeof mark[0] === 'bigint' && mark[0] !== 1n)
      throw new VaultError('NeedsNewerVersion')
    must(Array.isArray(mark) && mark.length === 3 && mark[0] === 1n)
    list(mark[1]!)
    sorted(bytes(16), id => id)(mark[2]!)
    return { list: mark[1] as List, ids: mark[2] as Uint8Array[] }
  }
  catch (error) {
    if (error instanceof VaultError && error.code === 'NeedsNewerVersion')
      throw error
    throw new VaultError('InvalidValue')
  }
}

export type Lacks = 'important' | 'other' | 'none'

export function lacks(shared: CborMap, mark: { list: List, ids: Uint8Array[] }): [Uint8Array, Lacks][] {
  return entriesOf(shared).filter(([, entry]) => !isInTrash(entry)).map(([id, entry]) => {
    const versions = [5n, 6n, 7n, 8n].flatMap(field => versionsOf(recordOf(entry), field))
    if (!mark.ids.some(other => equal(other, id)) || versions.some(([stamp]) => !covers(mark.list, stamp)))
      return [id, 'important']
    if (coversList(mark.list, included(entry)))
      return [id, 'none']
    return [
      id,
      hasOnlyItsFields(entry)
        ? 'other'
        : 'important',
    ]
  })
}
