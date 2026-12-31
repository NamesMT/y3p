import type { EntryView, VersionsView } from '../src/index'

// Invented data for `locked.html`.

const DAY = 24 * 60 * 60 * 1000
const now = Date.now()

export const bank: EntryView = {
  id: '01',
  kind: 'password',
  name: 'My bank',
  account: 'alex@example.com',
  icon: 'bank',
  hue: 261,
  websites: [
    { address: 'https://bank.example', subdomains: false },
  ],
  expiresOn: null,
  inTrashSince: null,
  conflicts: [],
  canEdit: true,
  locked: true,
  partlyLocked: false,
  sealed: ['password', 'notes'],
  period: null,
  changed: { at: now - 45 * DAY, device: 'Laptop' },
}
const code: EntryView = {
  ...bank,
  kind: 'code',
  sealed: ['otp'],
  period: 30,
}

function version(id: string, daysAgo: number, { unreadable = false, locked = false } = {}) {
  return {
    id,
    at: now - daysAgo * DAY,
    device: 'Laptop',
    otp: null,
    current: daysAgo === 45,
    conflicting: false,
    goesNext: false,
    unreadable,
    locked,
  }
}
export const versions: VersionsView[] = [
  {
    field: 'password',
    versions: [
      version('a', 45),
      version('b', 80, { unreadable: true }),
      version('c', 200),
    ],
  },
]

export const versionsAfter: VersionsView[] = [
  {
    field: 'password',
    versions: [
      version('a', 45),
      version('b', 80, { locked: true }),
    ],
  },
]

export interface State {
  shows: 'ask' | 'lock' | 'remove' | 'entry' | 'versions' | 'form'
  entry?: EntryView
  host?: string
  count?: number
  hasPasskey?: boolean
  onlyKit?: 'normal' | 'strict'
  error?: string
  isFinal?: boolean
  problem?: string
  result?: { unsealedCopies: number, copies: string[] }
  unreadable?: 'password'[]
}

const wrong = 'This is not the master password of this vault. Wait 2 seconds, then try again.'
const full = 'No space left on this device. Free some, then try again.'

/** What `locked.html?state=…` shows */
export const lockedStates: Record<string, State> = {
  ask: { shows: 'ask' },
  unnamed: {
    shows: 'ask',
    entry: { ...bank, name: '' },
  },
  fill: { shows: 'ask', host: 'https://signin.bank.example' },
  all: { shows: 'ask', count: 3 },
  kit: { shows: 'ask', count: 3, onlyKit: 'strict' },
  passkey: { shows: 'ask', hasPasskey: true },
  wrong: { shows: 'ask', hasPasskey: true, error: wrong },
  lock: { shows: 'lock' },
  locking: { shows: 'lock', isFinal: true },
  lockFailed: { shows: 'lock', problem: full },
  copies: {
    shows: 'lock',
    result: {
      unsealedCopies: 2,
      copies: ['1', '2'],
    },
  },
  copiesFailed: {
    shows: 'lock',
    result: {
      unsealedCopies: 2,
      copies: ['1'],
    },
    problem: full,
  },
  remove: { shows: 'remove' },
  removeFailed: { shows: 'remove', problem: full },
  conflict: {
    shows: 'remove',
    entry: {
      ...bank,
      conflicts: ['password'],
    },
  },
  entry: { shows: 'entry' },
  code: { shows: 'entry', entry: code },
  partly: {
    shows: 'entry',
    entry: {
      ...bank,
      partlyLocked: true,
      sealed: ['notes'],
    },
  },
  unsealedHere: {
    shows: 'entry',
    entry: { ...bank, unsealedHere: true },
  },
  unreadable: {
    shows: 'entry',
    unreadable: ['password'],
  },
  versions: { shows: 'versions' },
  // The lock was taken off.
  versionsAfter: {
    shows: 'versions',
    entry: { ...bank, locked: false, sealed: [] },
  },
  form: { shows: 'form' },
}
