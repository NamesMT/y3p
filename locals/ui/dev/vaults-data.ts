import type { CopiedVault, DifferenceView, DifferentFieldView, EarlierCopyView, EntryView, FreshKeysProps, FreshListProps, PlainParts, RemovedVaultView, StoreProblemView, VaultView } from '../src/index'

// Invented.

const at = (day: number, hour = 12, minute = 0) => new Date(2026, 11, day, hour, minute).getTime()
export const backupAt = at(25)

function entry(id: string, name: string, more: Partial<EntryView> = {}): EntryView {
  return {
    id,
    kind: 'code',
    name,
    account: 'alex@example.com',
    icon: null,
    hue: null,
    websites: [],
    expiresOn: null,
    inTrashSince: null,
    conflicts: [],
    canEdit: true,
    locked: false,
    partlyLocked: false,
    sealed: [],
    period: 30,
    changed: null,
    ...more,
  }
}

function secret(field: 'password' | 'notes' | 'otp' | 'siteRecoveryCodes' | 'usedRecoveryCodes', more: Partial<DifferentFieldView> = {}): DifferentFieldView {
  return {
    key: field,
    field,
    number: 0,
    inHistory: false,
    thereAt: at(24),
    hereAt: at(26),
    ...more,
  }
}

function plain(field: 'name' | 'account' | 'icon' | 'hue' | 'expiresOn' | 'website', address?: string): DifferentFieldView {
  return {
    key: address
      ? `${field} ${address}`
      : field,
    field,
    number: 0,
    address,
    inHistory: false,
    thereAt: null,
    hereAt: null,
  }
}

const github = entry('01', 'GitHub', { kind: 'password' })
const forum = entry('02', 'Old forum name', {
  kind: 'password',
  account: null,
  hue: 210,
  websites: [
    { address: 'https://forum.example.org', subdomains: false },
  ],
})
const cloudflare = entry('03', 'Cloudflare')

export function freshKeys(state: string): Omit<FreshKeysProps, 'changed'> {
  const old = { name: 'Personal', isOpen: true, storage: 'server' as const }
  const local = { ...old, storage: null }
  const base: Omit<FreshKeysProps, 'changed'> = {
    vault: 'Personal 2',
    old,
    backup: 'fine',
    sync: 'synced',
    isElsewhere: false,
    left: { entries: [], drafts: 0, others: 0 },
    trash: 0,
    refused: 0,
    hasUnknown: false,
  }
  const examples: Record<string, Partial<typeof base>> = {
    start: {
      backup: 'noKit',
      sync: 'off',
    },
    half: { backup: 'behind' },
    ready: { isElsewhere: true },
    done: {
      old: null,
      left: null,
      isElsewhere: true,
    },
    locked: {
      old: { ...old, isOpen: false },
      left: null,
    },
    lockedHere: {
      old: { ...local, isOpen: false },
      left: null,
      sync: 'off',
    },
    unchecked: { old: local, left: null, sync: 'off' },
    s3: {
      old: { ...old, storage: 's3' },
      sync: 'off',
    },
    drive: {
      old: { ...old, storage: 'googleDrive' },
      sync: 'off',
    },
    oneDrive: {
      old: { ...old, storage: 'oneDrive' },
      sync: 'off',
    },
    local: { old: local, sync: 'off' },
    left: {
      old: local,
      sync: 'off',
      left: {
        entries: [github],
        drafts: 1,
        others: 2,
      },
    },
    unknown: {
      old: local,
      sync: 'off',
      refused: 2,
      hasUnknown: true,
    },
    noBackup: { old: local, sync: 'off', backup: 'noBackup' },
    waiting: { sync: 'waiting' },
  }
  return {
    ...base,
    ...examples[state],
  }
}

export function freshList(state: string): FreshListProps['entries'] {
  const entries = [
    entry('04', 'Mail', {
      kind: 'password',
      websites: [
        { address: 'https://mail.example.org', subdomains: false },
      ],
    }),
    cloudflare,
    entry('05', 'Build server', { kind: 'token', account: 'alex.t' }),
    github,
    forum,
  ]
  if (state === 'long') {
    for (let i = 6; i <= 1000; i++)
      entries.push(entry(String(i), `Shop ${i}`))
  }
  return state === 'empty'
    ? []
    : entries.map(entry => ({ ...entry, isDone: state === 'done' || (state !== 'start' && (entry === forum || entry === cloudflare)) }))
}

export const differences: DifferenceView[] = [
  {
    id: github.id,
    there: github,
    here: 'live',
    now: github,
    fields: [
      secret('password'),
    ],
    canTake: true,
  },
  {
    id: forum.id,
    there: forum,
    here: 'live',
    now: {
      ...forum,
      name: 'Forum',
      account: 'alex.t',
      icon: 'chat',
      hue: 30,
      websites: [
        { address: 'https://forum.example.com', subdomains: true },
      ],
    },
    fields: [
      plain('name'),
      plain('account'),
      plain('icon'),
      plain('hue'),
      plain('website', 'https://forum.example.org'),
      plain('website', 'https://forum.example.com'),
      secret('password', { number: 1, inHistory: true }),
      secret('password', {
        number: 2,
        key: 'password 2',
        thereAt: at(20),
      }),
    ],
    canTake: true,
  },
  {
    id: cloudflare.id,
    there: cloudflare,
    here: 'inTrash',
    now: {
      ...cloudflare,
      inTrashSince: at(26),
    },
    fields: [
      secret('notes'),
      secret('siteRecoveryCodes', { inHistory: true }),
      secret('usedRecoveryCodes'),
    ],
    canTake: true,
  },
  {
    id: '04',
    there: entry('04', 'Mail'),
    here: 'erased',
    now: null,
    fields: [],
    canTake: true,
  },
  {
    id: '05',
    there: entry('05', 'Forum', {
      kind: 'token',
      inTrashSince: at(3),
      conflicts: ['token'],
    }),
    here: 'missing',
    now: null,
    fields: [],
    canTake: true,
  },
  {
    id: '06',
    there: entry('06', 'Passkey for the bank', { kind: null, account: null, canEdit: false }),
    here: 'missing',
    now: null,
    fields: [],
    canTake: false,
  },
]

/** The first has the extra lock. Of the last one, a secret does not open. */
export const lockedDifferences: DifferenceView[] = [
  {
    ...differences[0]!,
    there: {
      ...github,
      locked: true,
      sealed: ['password'],
    },
    now: {
      ...github,
      locked: true,
      sealed: ['password'],
    },
  },
  {
    ...differences[3]!,
    there: {
      ...differences[3]!.there,
      locked: true,
      sealed: ['otp'],
    },
  },
  {
    ...differences[0]!,
    id: '07',
    there: entry('07', 'My bank', {
      kind: 'password',
      locked: true,
      sealed: ['password'],
    }),
    now: null,
    here: 'missing',
    fields: [],
    canTake: false,
  },
  differences[5]!,
]

/** A password that only the trash of the copy has */
export const fromTrash: DifferenceView[] = [
  {
    ...differences[0]!,
    there: {
      ...github,
      inTrashSince: at(8),
    },
  },
]

/** 12 versions of one password */
export const manyVersions: DifferenceView[] = [
  {
    ...differences[0]!,
    fields: Array.from({ length: 12 }, (_, i) => secret('password', { key: `password ${i}`, number: i + 1 })),
  },
]

export const secrets: Record<string, string> = {
  '01 password there': 'old-Harbour-57',
  '01 password here': 'new-Lantern-84',
  '03 notes there': 'Use the team inbox.\nAsk Minh first.',
}

export const earlierCopies: EarlierCopyView[] = [
  {
    id: '1',
    savedAt: at(19, 18, 40),
    before: null,
    readable: true,
  },
  {
    id: '2',
    savedAt: at(21, 9, 5),
    before: 'import',
    readable: true,
  },
  {
    id: '3',
    savedAt: at(25, 7, 30),
    before: null,
    readable: false,
  },
  {
    id: '4',
    savedAt: at(26, 10, 15),
    before: 'restore',
    readable: true,
  },
  {
    id: '5',
    savedAt: at(26, 11, 20),
    before: null,
    readable: true,
  },
]

const [older, newer] = [
  at(24, 17, 5),
  at(26, 10, 15),
]
const NOTHING_ELSE = { earlier: null, isDamaged: false }
const NO_DATABASE = {
  state: 'noDatabase' as const,
  canRead: false,
  canReplace: false,
  notShown: [],
  lacksLast: [],
  oldAccess: [],
}
export const storeProblems: Record<string, StoreProblemView> = {
  copyNewer: {
    state: 'copyNewer',
    database: older,
    copy: newer,
    oldKey: 'password',
  },
  copyDifferent: {
    state: 'copyDifferent',
    database: older,
    copy: newer,
    oldKey: 'password',
  },
  sameDate: {
    state: 'copyDifferent',
    database: newer,
    copy: newer,
    oldKey: null,
  },
  olderThanMark: {
    state: 'olderThanMark',
    database: older,
    copy: newer,
    oldKey: 'both',
  },
  onlyDatabase: {
    state: 'olderThanMark',
    database: older,
    copy: null,
    oldKey: null,
  },
  missing: {
    state: 'missing',
    copy: { savedAt: newer, isLast: true },
    exported: { at: backupAt, kitId: '7M2K' },
    ...NOTHING_ELSE,
  },
  missingLast: {
    state: 'missing',
    copy: { savedAt: older, isLast: false },
    exported: null,
    ...NOTHING_ELSE,
  },
  gone: {
    state: 'missing',
    copy: null,
    exported: { at: backupAt, kitId: '7M2K' },
    ...NOTHING_ELSE,
  },
  goneForGood: {
    state: 'missing',
    copy: null,
    exported: null,
    ...NOTHING_ELSE,
  },
  onlyEarlier: {
    state: 'missing',
    copy: null,
    exported: null,
    ...NOTHING_ELSE,
    earlier: older,
  },
  earlierAndUnreadable: {
    state: 'missing',
    copy: null,
    exported: null,
    ...NOTHING_ELSE,
    earlier: older,
    isDamaged: true,
  },
  unreadable: {
    state: 'missing',
    copy: null,
    exported: null,
    ...NOTHING_ELSE,
    isDamaged: true,
  },
  busy: { state: 'busy' },
  newerDatabase: { state: 'newerDatabase' },
  noDatabase: { ...NO_DATABASE, canRead: true },
  noDatabaseOlder: {
    ...NO_DATABASE,
    canRead: true,
    notShown: ['Work'],
    lacksLast: ['Personal'],
  },
  noDatabaseUnread: {
    ...NO_DATABASE,
    notShown: ['Personal'],
  },
  stillNoDatabase: {
    ...NO_DATABASE,
    canRead: true,
    canReplace: true,
  },
  stillNoDatabaseLost: {
    ...NO_DATABASE,
    canRead: true,
    canReplace: true,
    notShown: ['Work', 'Team'],
    lacksLast: ['Personal'],
    oldAccess: ['Personal'],
  },
  stillNoDatabaseUnread: {
    ...NO_DATABASE,
    canReplace: true,
    notShown: ['Personal'],
  },
  diskFull: { state: 'diskFull', canRead: true },
  diskFullOlder: {
    state: 'diskFull',
    canRead: true,
    lacksLast: true,
  },
  diskFullUnread: { state: 'diskFull', canRead: false },
}

function vault(number: number, name: string | null, more: Partial<VaultView> = {}): VaultView {
  return {
    number,
    name,
    open: name !== null,
    readOnly: false,
    removed: false,
    backup: { state: 'fine', exportedAt: backupAt },
    trashDue: 0,
    ...more,
  }
}
export const vaults: VaultView[] = [
  vault(1, 'Personal'),
  vault(2, null),
  vault(4, 'Shared with the whole family and its friends', {
    readOnly: true,
    backup: { state: 'none', kitSaved: false },
  }),
]
export const removedVaults: RemovedVaultView[] = [
  {
    number: 3,
    name: 'Old work',
    removedAt: at(20),
    changedAt: at(1),
    lastBackup: {
      at: at(1),
      kit: '7M2K',
      doubt: null,
    },
    inUse: false,
  },
  {
    number: 5,
    name: null,
    removedAt: at(22),
    changedAt: null,
    lastBackup: null,
    inUse: false,
  },
  {
    number: 6,
    name: 'Personal',
    removedAt: at(23),
    changedAt: at(23),
    lastBackup: {
      at: at(2),
      kit: null,
      doubt: null,
    },
    inUse: true,
  },
]

export function copied(isBackedUp: boolean, isWhole: boolean, newer: CopiedVault['newer'] = { entries: [], others: 0 }): CopiedVault {
  return {
    name: 'Personal 2',
    copied: isWhole ? 16 : 15,
    refused: isWhole
      ? []
      : [differences[5]!.there],
    conflicts: isWhole
      ? []
      : [forum],
    hasUnknown: false,
    isBackedUp,
    hasKit: isBackedUp,
    drafts: 0,
    newer,
    isWhole: isWhole && !!newer && !newer.entries.length && !newer.others,
  }
}

export function plainParts(state: string): PlainParts {
  return {
    entries: state === 'nothing'
      ? 0
      : 16,
    trash: state === 'nothing'
      ? 0
      : 4,
    codes: state === 'nothing'
      ? 0
      : 11,
    omittedPasskeys: state === 'links' || state === 'csv'
      ? 2
      : 0,
    omittedRecoveryCodes: state === 'links' || state === 'csv'
      ? 1
      : 0,
    unreadablePasskeys: state === 'damaged'
      ? ['Forum']
      : [],
    passwords: state === 'nothing'
      ? 0
      : 3,
    locked: state === 'locked' || state === 'damaged'
      ? 2
      : 0,
    unreadable: state === 'damaged'
      ? ['My bank', '']
      : [],
    leftOut: state === 'newer'
      ? ['Northwind', '']
      : [],
    hasUnknown: state === 'newer' || state === 'unknown',
  }
}
