import type { EntryView } from '../model'

/** A login imported with both credentials keeps all its password controls. */
export function isPasskeyOnly(entry: EntryView | null | undefined): boolean {
  return !!entry?.sitePasskey && !entry.hasPassword
}
