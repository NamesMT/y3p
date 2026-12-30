import type { SyncNote } from '@local/ui'
import type { Report } from '@y3p/core'

// What sync found out and the user should know, until they dismiss it. All pages of this browser share it.

/** What a sync came to. Only one with `unread` has read all others. */
export interface Heard { type: string, reports?: Report[], unread?: string[] }

/** About one device or entry */
export interface Note { type: SyncNote['type'], id: string }

export interface Notes {
  notes: Note[]
  /** Dismissed, but still so. They are said again after it was over once. */
  hidden: Note[]
}

/** Each sync says them again, as long as they are so. */
const LASTING: SyncNote['type'][] = [
  'missing',
  'unreadable',
  'newer',
  'removedChanged',
]

const TYPES: Partial<Record<Report['type'], SyncNote['type']>> = {
  missing: 'missing',
  olderThanKnown: 'older',
  differentThanKnown: 'older',
  unreadable: 'unreadable',
  notRecognised: 'newer',
  needsNewerVersion: 'newer',
  removedDeviceChanged: 'removedChanged',
  storageWentBack: 'lost',
  entryCameBack: 'back',
}

const isSame = (a: Note, b: Note) => a.type === b.type && a.id === b.id
const without = (notes: Note[], others: Note[]) => notes.filter(note => !others.some(other => isSame(note, other)))
const isLasting = ({ type }: Note) => LASTING.includes(type)

/** `own`: this device. Gives the same object if nothing is new. */
export function notesAfter(before: Notes, result: Heard, own: string): Notes {
  if (!result.reports)
    return before
  const found: Note[] = []
  for (const report of result.reports) {
    let type = TYPES[report.type]
    let id = 'device' in report
      ? report.device.toHex()
      : 'id' in report
        ? report.id.toHex()
        : own
    if (!type)
      continue
    if (id === own) {
      // A newer version of itself stops sync, and that is said there.
      if (type === 'newer')
        continue
      type = 'lost'
      id = own
    }
    if (!found.some(note => isSame(note, { type: type!, id })))
      found.push({ type, id })
  }
  // Only a whole round says that something is over, and nothing about what it could not read. While it could not read a
  // file, it does not say what is missing.
  const isOver = (note: Note) => !!result.unread && isLasting(note)
    && !(note.type === 'missing'
      ? result.unread.length
      : result.unread.includes(note.id)) && !found.some(other => isSame(note, other))
  const hidden = before.hidden.filter(note => !isOver(note))
  const stays = before.notes.filter(note => !isOver(note))
  const added = without(without(found, stays), hidden)
  return added.length || hidden.length !== before.hidden.length || stays.length !== before.notes.length
    ? {
        notes: [
          ...stays,
          ...added,
        ],
        hidden,
      }
    : before
}

export function dismissed({ notes, hidden }: Notes, type: SyncNote['type']): Notes {
  const gone = notes.filter(note => note.type === type)
  return {
    notes: without(notes, gone),
    hidden: [
      ...hidden,
      ...gone.filter(isLasting),
    ],
  }
}

export function grouped(notes: Note[]): SyncNote[] {
  const groups = Map.groupBy(notes, ({ type }) => type)
  return Array.from(groups, ([type, notes]) => ({
    type,
    ids: notes.map(({ id }) => id),
  }))
}
