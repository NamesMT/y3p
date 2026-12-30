import type { LockAfter } from '@local/ui'
import { platform } from '../platform'

// The keys of the open vaults and their times, in `platform.session`: it is only in memory.

export const MINUTE = 60_000

/** For how long at most "Every time" leaves a vault open, and one whose key could not be kept. */
export const OWN_TIME = 5 * MINUTE

/**
 * `open-<number>` is for every page. `own-<number>-<page>` is that of a page that has a vault open "Every time",
 * and has no key: that never leaves the page. So none writes over the time of another.
 */
interface Value {
  /** Chrome gives bytes back as an `ArrayBuffer`. */
  key?: ArrayBuffer | Uint8Array<ArrayBuffer>
  until: number
}

export interface Kept {
  name: string
  number: number
  until: number
  /** `null` for "Every time". */
  key: Uint8Array | null
}

const page = crypto.getRandomValues(new Uint8Array(16)).toHex()
export const openName = (number: number): string => `open-${number}`
/** Of this page. */
export const ownName = (number: number): string => `own-${number}-${page}`

/** Whether a value of `platform.session` says that this page may have a vault open. */
export const isOfThisPage = (name: string): boolean => name.startsWith('open-') || name.endsWith(`-${page}`)

/** The number of the vault to which a value belongs. */
export function numberOf(name: string): number | null {
  const number = /^(?:open-(\d+)|own-(\d+)-[0-9a-f]+)$/.exec(name)
  return number && Number(number[1] ?? number[2])
}

/** Also those whose time is over. Who calls this wipes the keys that it does not use. */
export async function readKept(): Promise<Kept[]> {
  const found = await platform.session.get<Record<string, Value>>(null)
  return Object.entries(found).flatMap(([name, { key, until }]) => {
    const number = numberOf(name)
    return number === null
      ? []
      : {
          name,
          number,
          until,
          // No other copy, or nobody would wipe the first one.
          key: key instanceof ArrayBuffer
            ? new Uint8Array(key)
            : key ?? null,
        }
  })
}

/** The same without the keys. */
export async function readTimes(): Promise<Omit<Kept, 'key'>[]> {
  return (await readKept()).map(({ key, ...value }) => {
    key?.fill(0)
    return value
  })
}

/** Together with a new beat: see `locking.ts`. Gives what was written. */
export async function writeKey(number: number, key: Uint8Array, lockAfter: LockAfter): Promise<{ name: string, until: number }> {
  const beat = Date.now()
  const isOwn = lockAfter === 'everyTime'
  const until = beat + (isOwn
    ? OWN_TIME
    : lockAfter * MINUTE)
  const name = isOwn
    ? ownName(number)
    : openName(number)
  await platform.session.set({
    beat,
    [name]: isOwn
      ? { until }
      : { key, until },
  })
  return { name, until }
}

/** Takes the key from all pages, and the time of this one. */
export async function removeKey(number: number): Promise<void> {
  await platform.session.remove([
    openName(number),
    ownName(number),
  ])
}
