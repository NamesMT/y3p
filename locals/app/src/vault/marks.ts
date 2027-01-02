import type { Mark } from '../store/compare'
import type { Place } from '../store/database'
import type { DatabaseState } from '../store/save'
import { platform } from '../platform'
import { isSamePlace, PLACES } from '../store/database'

// What pages keep for the store in `platform.local`, which workers do not have. Nothing here is a secret that can be read.

const nameOf = (number: number): string => `mark-${number}`

async function read<T>(name: string): Promise<T | undefined> {
  const { [name]: value } = await platform.local.get<Record<string, T>>(name)
  return value
}

export async function readMark(number: number): Promise<Mark | null> {
  return await read<Mark>(nameOf(number)) ?? null
}

export async function writeMark(number: number, mark: Mark): Promise<void> {
  await platform.local.set({ [nameOf(number)]: mark })
  // A page can wake with an answer from before this vault was forgotten.
  if ((await forgottenNumbers()).includes(number))
    await platform.local.remove(nameOf(number))
}

/** The numbers of the vaults that were saved on this device, also if the database has lost them. */
export async function markedNumbers(): Promise<number[]> {
  const found = await platform.local.get(null)
  return Object.keys(found).flatMap(name => /^mark-(\d+)$/.exec(name)?.[1] ?? []).map(Number)
}

/** The greatest number that was ever used. Who removes a mark first writes its number as `lastNumber`. */
export async function lastNumber(): Promise<number> {
  // Someone forgetting a vault writes the number before removing its mark. Read in reverse order.
  const marks = await markedNumbers()
  return Math.max(await read<number>('lastNumber') ?? 0, ...marks)
}

// Where the database is, and whether it opens. `stopped` is in the session, which is empty after a new start.
// Whoever writes both does so in an order in which nobody can read a new state as an old one.

export async function databaseState(): Promise<DatabaseState> {
  const { stopped = null } = await platform.session.get<Partial<DatabaseState>>('stopped')
  const { place = PLACES[0]!, hasOld = false, hasFailed = false } = await platform.local.get<Partial<DatabaseState>>(['place', 'hasOld', 'hasFailed'])
  return { place, hasOld, hasFailed, stopped }
}

/** One after the other: the first page of a run of Chrome says for all whether it is the first one that failed. */
function decide<T>(run: () => Promise<T>): Promise<T> {
  return navigator.locks.request('stopped', {
    signal: AbortSignal.timeout(5000),
  }, run)
}

/** The database at this place did not open in two workers. Gives whether nobody tries it any more. */
export async function stopDatabase(failed: Place): Promise<boolean> {
  return await decide(async () => {
    const { place, hasFailed, stopped } = await databaseState()
    if (!isSamePlace(place, failed))
      return false
    if (!stopped) {
      await platform.session.set({
        stopped: hasFailed
          ? 'replace'
          : 'restart',
      } satisfies Partial<DatabaseState>)
      await platform.local.set({ hasFailed: true } satisfies Partial<DatabaseState>)
    }
    return true
  })
}

/** It opened, so the next failure is a first one again. */
export async function databaseOpened(): Promise<void> {
  await decide(async () => {
    if (!(await databaseState()).stopped)
      await forgetFailure()
  })
}

/** Also after an update: that empties the session storage, but Chrome was not started again. */
export async function forgetFailure(): Promise<void> {
  await platform.local.remove('hasFailed')
}

/** Another database may be there from now on. */
export async function beginDatabase(): Promise<void> {
  await platform.local.set({ hasOld: true } satisfies Partial<DatabaseState>)
}

/** The vaults are here now. In one write, which begins at once: a page can close while it waits for something. */
export async function useDatabase(place: Place): Promise<void> {
  await platform.local.set({ place, hasFailed: false } satisfies Partial<DatabaseState>)
  await platform.session.remove('stopped')
}

export async function endOldDatabase(): Promise<void> {
  await platform.local.remove('hasOld')
}

/** Some damaged records may remain. Keep their numbers out of the list, also after a late mark. */
export async function forgottenNumbers(): Promise<number[]> {
  return await read<number[]>('forgotten') ?? []
}

/** The vaults that are deleted for good, but not to the end yet. */
export async function erasingNumbers(): Promise<number[]> {
  return await read<number[]>('erasing') ?? []
}

/** Its number stays in `forgotten`. */
export async function endErasing(number: number): Promise<void> {
  // Again: another page can have written one meanwhile.
  await removeValues(number)
  await navigator.locks.request('lastNumber', {
    signal: AbortSignal.timeout(5000),
  }, async () => {
    await platform.local.set({
      erasing: (await erasingNumbers()).filter(other => other !== number),
    })
  })
}

/** When the vault was synced the last time: see `sync/pages.ts`. */
export const syncedName = (number: number) => `synced-${number}`
/** Sealed: see `sync/saved-logins.ts`. */
export const loginName = (number: number) => `login-${number}`

async function removeValues(number: number): Promise<void> {
  await platform.local.remove([
    nameOf(number),
    `settings-${number}`,
    `tries-${number}`,
    syncedName(number),
    loginName(number),
  ])
}

/** Under the vault lock. Serialise changes to the greatest number that was ever used. */
export async function forgetNumber(number: number, erase = false): Promise<void> {
  await navigator.locks.request('lastNumber', {
    signal: AbortSignal.timeout(5000),
  }, async () => {
    // In one write: from then on, no page offers it, and one that starts erases what is left.
    await platform.local.set({
      ...(erase && {
        erasing: [
          ...new Set([
            ...await erasingNumbers(),
            number,
          ]),
        ],
      }),
      lastNumber: Math.max(number, await lastNumber()),
      forgotten: [
        ...new Set([
          ...await forgottenNumbers(),
          number,
        ]),
      ],
    })
    await removeValues(number)
  })
}
