import { platform } from '../platform'

// How often in a row a wrong password was typed for a vault, in `platform.local`. Only the count is kept,
// never a time: so a wrong clock cannot lock anybody out. Each page counts the wait from its own start.

const nameOf = (number: number): string => `tries-${number}`

/** In milliseconds: how long the next try has to wait after so many wrong ones. */
export function waitAfter(tries: number): number {
  return tries < 5
    ? 0
    : Math.min(2 ** (tries - 4), 30) * 1000
}

export async function readTries(number: number): Promise<number> {
  const { [nameOf(number)]: tries } = await platform.local.get<Record<string, number>>(nameOf(number))
  return tries ?? 0
}

/** On a full disk this fails, and codes can still be read then. */
export async function writeTries(number: number, tries: number): Promise<void> {
  await platform.local.set({ [nameOf(number)]: tries }).catch(() => {})
}
