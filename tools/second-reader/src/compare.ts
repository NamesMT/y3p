// merging.md, section 12: comparing with another copy, bringing values back, and what a backup lacks.

import type { CborMap, Value } from './cbor.ts'
import type { Item, Version } from './fields.ts'
import type { LockInput } from './lock.ts'
import type { List, Stamp } from './shapes.ts'
import type { Vault } from './vault.ts'
import { equal, hex } from './bytes.ts'
import { compareValues, decode, encode } from './cbor.ts'
import { greatestTick, noteTime } from './clock.ts'
import { itemsOf, newStamp, putEntry, putField, putItem, restored, setLocked, writeVersion } from './edit.ts'
import { check, VaultError } from './errors.ts'
import { canHave, compareStamps, covers, coversList, isHistory, isKnownType, isReservedForSecrets, joinLists, PASSKEY, PASSKEY_INFO, readHistory, RECOVERY_CODES, USED_CODES, versionsOf } from './fields.ts'
import { entryLock, hasSealed, isLocked, isLockedInCopies, openEntry, sealEntry, secretFields, SECRETS } from './lock.ts'
import { bytes, list, must, sorted } from './shapes.ts'
import { checkSize, checkTakesEdits, copyOf, devicesOf, entriesOf, erasedOf, included, isInTrash, lookUp, recordOf } from './vault.ts'

const WEBSITES = 10n
const MAX_VERSIONS = 11
const MAX_WRITES = 10

export type Here = 'live' | 'trash' | 'erased' | 'missing'

/** What can be taken of an entry. The value of field 258 is the list of ids that are missing here. */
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
  mine?: CborMap
  theirs: CborMap
  lockedHere: boolean
  lockedInCopy: boolean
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
/** From field 17 on, `null` is a value. */
const isEmptyVersion = (field: bigint, value: Value | undefined): boolean => isEmpty(value) && !(value === null && isReservedForSecrets(field))
function isSame(a: Value | undefined, b: Value | undefined): boolean {
  return isEmpty(a)
    ? isEmpty(b)
    : !isEmpty(b) && compareValues(a!, b!) === 0
}

const singleOf = (record: CborMap, field: bigint): Value | undefined => (record.get(field) as Value[] | undefined)?.[2]
function websitesOf(record: CborMap): Map<string, Value> {
  return new Map(
    itemsOf(record)
      .filter(([, , value]) => value !== null)
      .map(([key, , value]) => [key as string, value]),
  )
}

/** The used recovery codes of the copy that have no mark here: as a difference, or nothing. */
function missingMarks(here: CborMap, copy: CborMap): { field: bigint, value: Value }[] {
  const mine = itemsOf(here, USED_CODES)
  const ids = itemsOf(copy, USED_CODES)
    .map(([id]) => id)
    .filter(id => !mine.some(([other]) => compareValues(other, id) === 0))
  return ids.length === 0
    ? []
    : [
        { field: USED_CODES, value: ids },
      ]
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
    if (isEmptyVersion(field, value) || seen.some(other => compareValues(other, value) === 0))
      continue
    seen.push(value)
    const isCurrent = version === current
    const earlier = newestWith(value)?.[0]
    wouldLose ||= earlier === undefined
    const inUse = versions.at(-1)?.[1]
    const differs = isCurrent
      ? inUse === undefined || compareValues(value, inUse) !== 0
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
  for (const field of [PASSKEY, RECOVERY_CODES])
    differences.push(...historyDifferences(here, copy, field, false))
  differences.push(...missingMarks(here, copy))
  return differences
}

export function hasOnlyItsFields(entry: CborMap): boolean {
  const type = entry.get(1n) as bigint
  return isKnownType(type) && [
    ...recordOf(entry).keys(),
  ].every(field => canHave(type, field))
}

function unknownFields(record: CborMap): [bigint, Value][] {
  return [...record].filter(([field]) => field < 1n || (field > 10n && ![
    16n,
    PASSKEY,
    PASSKEY_INFO,
    RECOVERY_CODES,
    USED_CODES,
  ].includes(field)))
}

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

export interface CompareInput extends LockInput {
  copyLockKey?: Uint8Array
}

export function compareWith(vault: Vault, copy: Copy, input: CompareInput): Compared[] {
  const opened = (side: Vault | Copy, key?: Uint8Array) => new Map(entriesOf(side.shared).map(([id, entry]) => [
    hex(id),
    openEntry(entry, side.vaultId, id, key),
  ]))
  const local = opened(vault, input.lockKey)
  const other = opened(copy, input.copyLockKey)
  return entriesOf(copy.shared).flatMap(([id, original]): Compared[] => {
    const mine = local.get(hex(id))
    const theirs = other.get(hex(id))!
    const here = whereIs(vault.shared, id)
    const isTrashedInCopy = isInTrash(theirs)
    let differences: Difference[] = []
    if (mine && isTrashedInCopy) {
      const lost = secretFields(theirs).flatMap(field => historyDifferences(recordOf(mine), recordOf(theirs), field, true))
      if (lost.length === 0)
        return []
      differences = lost.filter(difference => 'field' in difference && isHistory(difference.field))
    }
    else if (mine) {
      differences = differencesOf(recordOf(mine), recordOf(theirs))
      if (here === 'live' && differences.length === 0 && !hasOtherParts(mine, theirs))
        return []
    }
    const canBeTaken = !copy.needsNewer && hasOnlyItsFields(theirs) && !hasSealed(theirs) && (!mine
      || (!hasSealed(mine) && mine.get(1n) === theirs.get(1n) && unknownFields(recordOf(mine)).length === 0
        && !differences.some(difference => 'field' in difference && difference.field === PASSKEY)))
    return [
      {
        id,
        here,
        mine,
        theirs,
        lockedHere: !!mine && isLocked(entryAt(vault.shared, id)!),
        lockedInCopy: isLockedInCopies(original),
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
  const wanted: Write | undefined = mine && !isEmptyVersion(field, mine[1]) && isEmptyVersion(field, theirs?.[1])
    ? { field, value: mine[1] }
    : theirs && { field, value: theirs[1], version: theirs[0] }
  const last = writes.at(-1)
  return !last || !wanted || compareValues(last.value, wanted.value) === 0
    ? []
    : [wanted]
}

export function bringBack(vault: Vault, copy: Copy, picks: Picked[], input: CompareInput): Vault {
  checkTakesEdits(vault) // 1
  const isSameVault = equal(vault.vaultId, copy.vaultId) && equal(vault.vaultKey, copy.vaultKey)
  const listed = compareWith(vault, copy, input)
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
    const { mine, theirs } = plan.compared
    return mine
      ? {
          ...plan,
          writes: inWriteOrder(plan, recordOf(mine), recordOf(theirs)),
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

  check(input.lockKey !== undefined || inOrder.every(({ compared }) =>
    !compared.lockedHere && !compared.lockedInCopy), 'Locked')
  const result = copyOf(vault)
  if (isSameVault && greatestTick(copy.shared) > (result.notes.get(3n) as bigint))
    result.notes.set(3n, greatestTick(copy.shared))
  // What nobody had replaced before this edit stays.
  const openBefore = new Map<string, Stamp[]>()
  for (const { compared, writes } of inOrder) {
    const { id, theirs, lockedHere, lockedInCopy } = compared
    const before = entryAt(vault.shared, id)
    let entry = before ?? copyEntry(result, theirs, { withNulls: true, seesSource: isSameVault, locked: lockedInCopy })
    // No value: only a new edit keeps it out of the erased list.
    if (isInTrash(entry) || (compared.here === 'erased' && !included(entry).length))
      entry = restored(result, entry)
    for (const write of writes) {
      if ('field' in write && write.field === USED_CODES) {
        for (const used of write.value as Uint8Array[])
          entry = putItem(entry, USED_CODES, used, newStamp(result), 1n)
        continue
      }
      const stamp = newStamp(result)
      if ('address' in write) {
        entry = putItem(entry, WEBSITES, write.address, stamp, write.value)
      }
      else if (isHistory(write.field)) {
        const old = recordOf(entry).get(write.field)
        const key = `${hex(id)} ${write.field}`
        if (!openBefore.has(key)) {
          openBefore.set(key, old
            ? readHistory(old).open.map(([at]) => at)
            : [])
        }
        const history = writeVersion(old, stamp, write.value, {
          open: openBefore.get(key),
          alsoSeen: isSameVault ? write.version : undefined,
        })
        entry = putField(entry, write.field, history, stamp)
      }
      else {
        entry = putField(entry, write.field, [0n, stamp, write.value], stamp)
      }
    }
    if (before && lockedInCopy)
      entry = setLocked(result, entry, 1n)
    if (lockedHere || lockedInCopy)
      entry = sealEntry(entry, entryLock(input.lockKey!, vault.vaultId, id), input.nonce, before)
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
  const sortedWrites: Write[] = [...writes].sort((a, b) => {
    if ('address' in a && 'address' in b)
      return compareValues(a.address, b.address)
    if ('version' in a && 'version' in b && a.field === b.field)
      return compareStamps(a.version!, b.version!)
    return Number(fieldOf(a) - fieldOf(b))
  })
  // A list never comes back without the marks of its codes.
  if (writes.some(write => fieldOf(write) === RECOVERY_CODES) && !writes.some(write => fieldOf(write) === USED_CODES))
    sortedWrites.push(...missingMarks(here, copy))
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
export function copyEntry(target: Vault, source: CborMap, { withNulls, seesSource, locked }: { withNulls: boolean, seesSource: boolean, locked: boolean }): CborMap {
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
  const stampNow = (): Stamp => newStamp(target)
  const record = recordOf(source)
  for (const field of [
    ...record.keys(),
  ].sort((a, b) => Number(a - b))) {
    if (field === 16n && locked)
      continue
    const value = record.get(field)!
    if (isHistory(field)) {
      for (const [at, version] of versionsToCopy(value)) {
        const stamp = stampNow()
        const history = writeVersion(recordOf(entry).get(field), stamp, version, {
          alsoSeen: seesSource ? at : undefined,
        })
        entry = putField(entry, field, history, stamp)
      }
    }
    else if (field === WEBSITES || field === USED_CODES) {
      for (const [key, , item] of itemsOf(record, field)) {
        if (withNulls || item !== null)
          entry = putItem(entry, field, key, stampNow(), item)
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
  return locked
    ? setLocked(target, entry, 1n)
    : entry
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
    const versions = SECRETS.flatMap(field => versionsOf(recordOf(entry), field))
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
