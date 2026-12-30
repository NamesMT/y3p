import type { EntryView } from '../model'

/** What is in a new vault, after it was saved with the entries of another one. */
export interface CopiedVault {
  name: string
  copied: number
  /** Not copied, because only a later version understands them */
  refused: EntryView[]
  /** Of which only the newest value is in use */
  conflicts: EntryView[]
  /** Something that belongs to no entry was not copied, because only a later version understands it. */
  hasUnknown: boolean
  /** Unsaved forms of the old vault: only that has them. */
  drafts: number
  /**
   * What the old vault has got since it was copied: entries that are new or have a new secret, and how many have
   * smaller changes. `null` if nobody could look.
   */
  newer: { entries: EntryView[], others: number } | null
  /** Entries in the trash of the old vault that the user left there */
  trash: number
  /** The old vault has nothing that the new one lacks. */
  isWhole: boolean
  /** The kit of the new vault was saved. It still needs a backup. */
  hasKit: boolean
  /** Both were saved. Then the old vault can go. */
  isBackedUp: boolean
}
