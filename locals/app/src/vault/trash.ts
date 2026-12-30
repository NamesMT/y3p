import type { EntryView } from '@local/ui'

const LATER = 30 * 24 * 3_600_000

/** Whether the reminder of the trash still waits. If `laterAt` is in the future, the clock was wrong then, or is now. */
export function isPutOff(laterAt: number | null, now: number): boolean {
  return laterAt !== null && laterAt <= now && now - laterAt < LATER
}

/** The ids of those that are due: the oldest ones, as many as the vault has counted. */
export function dueOf(entries: readonly EntryView[], number: number): string[] {
  return entries
    .filter(({ inTrashSince }) => inTrashSince !== null)
    .sort((a, b) => a.inTrashSince! - b.inTrashSince!)
    .slice(0, number)
    .map(({ id }) => id)
}
