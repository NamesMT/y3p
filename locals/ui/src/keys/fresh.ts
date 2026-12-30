import type { EntryView, StorageType } from '../model'

export interface FreshKeysProps {
  vault: string
  /** Null once removed here. */
  old: { name: string, isOpen: boolean, storage: StorageType | null } | null
  /** Only an exported file counts here. */
  backup: 'noKit' | 'noBackup' | 'behind' | 'fine'
  sync: 'off' | 'waiting' | 'synced'
  isElsewhere: boolean
  changed: { done: number, all: number }
  /** What only the old vault has. Null while locked or if the check failed. */
  left: { entries: EntryView[], others: number, drafts: number } | null
  /** How many entries only the trash of the old vault has */
  trash: number
  refused: number
  hasUnknown: boolean
  working?: boolean
  problem?: string
}

export interface FreshListProps {
  vault: string
  entries: (EntryView & { isDone: boolean })[]
  working?: boolean
  problem?: string
}
