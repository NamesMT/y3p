import type { Announced } from '../vault/protocol'
import { platform } from '../platform'
import { readSettings } from '../settings'
import { markedNumbers } from '../vault/marks'
import { MINUTE, openName, readTimes } from './keys'

// What pages and the background worker do to lock vaults. Each page that has one open then ends its worker:
// see `openVaults`.

/** In `localStorage`, which can be read at once: how often this vault was locked for all pages of a website. */
const lockName = (number: number): string => `locked-${number}`
const readLocks = (number: number): number => Number(localStorage.getItem(lockName(number)))

/** What `lockEverywhere` changes. A page that slept compares it, before it shows anything. */
export function locksOf(number: number): number {
  try {
    return readLocks(number)
  }
  // Without this storage there is still the channel.
  catch {
    return 0
  }
}

const asleep = new EventTarget()
/** For the parts of this page of a website: the computer was asleep. */
export const sayAsleep = (): void => void asleep.dispatchEvent(new Event('asleep'))

/** For what a page has beside an open vault, when the computer locks. Gives what ends it. */
export function onComputerLock(run: () => void): () => void {
  const channel = new BroadcastChannel('y3p')
  channel.onmessage = ({ data }: MessageEvent<Announced>) => {
    if ('computer' in data)
      run()
  }
  asleep.addEventListener('asleep', run)
  return () => {
    channel.close()
    asleep.removeEventListener('asleep', run)
  }
}

/** How long the beat may be missing. It comes every minute while a vault is open. */
const GAP = 3 * MINUTE

/**
 * Locks a vault in every page. The channel is the fast way, and the only one to a page that Chrome has frozen.
 * If this ends in between, the storage says it, and the pages that have heard it remove the key too.
 */
export async function lockEverywhere(channel: BroadcastChannel, number: number): Promise<void> {
  const say = (): void => channel.postMessage({ lock: number } satisfies Announced)
  if (platform.isWebsite) {
    try {
      localStorage.setItem(lockName(number), String(readLocks(number) + 1))
    }
    catch {}
  }
  say()
  // In the same moment: a popup can close right after the click.
  const removed = platform.session.remove(openName(number))
  const kept = await readTimes()
  await removed
  await platform.session.remove(kept.filter(value => value.number === number).map(({ name }) => name))
  // For a page that had read the key just before.
  say()
}

/**
 * Whether the computer was probably asleep since the last beat, or its clock has jumped. Never while no vault is
 * open: then there is no beat either, and a lock at the next try to unlock would end that try.
 */
export async function hasSlept(): Promise<boolean> {
  const { beat } = await platform.session.get<{ beat?: number }>('beat')
  return beat !== undefined && Math.abs(Date.now() - beat) > GAP && (await readTimes()).length > 0
}

/** Locks the vaults that lock with the computer. Of all, because one can be open in a page alone. */
export async function lockWithComputer(lock: (number: number) => Promise<void>): Promise<void> {
  // A vault can have a key and no mark, and one of the two may not be readable.
  const [marked, kept] = await Promise.all([
    markedNumbers().catch(() => []),
    readTimes().catch(() => []),
  ])
  const numbers = new Set([
    ...marked,
    ...kept.map(({ number }) => number),
  ])
  await Promise.all([...numbers].map(async (number) => {
    // In doubt, it locks.
    const isWanted = await readSettings(number).then(settings => settings.lockWithComputer, () => true)
    if (isWanted)
      await lock(number)
  }))
}
