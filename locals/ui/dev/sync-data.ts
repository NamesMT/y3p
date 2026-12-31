import type { DeviceView, EntryView, FollowerView, GoingView, RemovedDevicesView, SyncPause, SyncView } from '../src/index'

// Invented.

function line(state: SyncView['state'], more: Partial<SyncView> = {}): SyncView {
  return {
    type: 'server',
    address: 'https://y3p.example.org',
    state,
    at: Date.now() - 5 * 60_000 - 1000,
    isBusy: false,
    newPassword: false,
    newKit: false,
    notes: [],
    device: { name: 'Chrome on Linux', isTaken: false },
    isElsewhere: true,
    devices: { a1: 'Chrome on Windows', b2: '' },
    old: null,
    waiting: [],
    ...more,
  }
}

const reasons: SyncPause[] = [
  'ask',
  'permission',
  'removed',
  'tooLarge',
  'tooLargeTogether',
  'newerVersion',
  'moved',
  'freshKeys',
  'refused',
  'gone',
  'full',
  'notStorage',
  'clock',
  'region',
]

const drive: Partial<SyncView> = { type: 'googleDrive', address: 'https://www.googleapis.com', account: 'alex@example.com' }
const one: Partial<SyncView> = { ...drive, type: 'oneDrive', address: 'https://graph.microsoft.com' }

/** By the state in the address of the page */
export const lines: Record<string, SyncView | null> = {
  none: null,
  synced: line({ type: 'synced' }),
  first: line({ type: 'synced' }, { at: null }),
  s3: line({ type: 'synced' }, { type: 's3', address: 'https://s3.example.org/vaults' }),
  drive: line({ type: 'synced' }, drive),
  oneDrive: line({ type: 'synced' }, one),
  oneDriveSignIn: line({ type: 'paused', why: 'signIn' }, one),
  oneDriveGone: line({ type: 'paused', why: 'gone' }, one),
  driveOffline: line({ type: 'offline', why: 'unreachable', next: Date.now() + 5 * 60_000 }, drive),
  ...Object.fromEntries(([
    'signIn',
    'account',
    'refused',
    'gone',
    'full',
    'permission',
  ] as const).map(why => [
    `drive${why[0]!.toUpperCase()}${why.slice(1)}`,
    line({ type: 'paused', why }, drive),
  ])),
  partly: line({
    type: 'partly',
    unread: ['a1', 'b2'],
  }),
  waiting: line({ type: 'waiting' }),
  sameName: line({ type: 'synced' }, {
    device: { name: 'Chrome on Windows', isTaken: true },
  }),
  uploading: line({ type: 'uploading' }),
  offline: line({ type: 'offline', why: 'device', next: Date.now() + 40_000 }),
  unreachable: line({ type: 'offline', why: 'unreachable', next: Date.now() + 5 * 60_000 }),
  slow: line({ type: 'offline', why: 'slow', next: Date.now() + 60_000 }, { type: 's3', address: 'https://s3.example.org/vaults', at: Date.now() - 3 * 24 * 60 * 60_000 }),
  tooBusy: line({ type: 'offline', why: 'busy', next: Date.now() + 2 * 60_000 }, { at: null }),
  busy: line({ type: 'synced' }, { isBusy: true }),
  notes: line({ type: 'synced' }, {
    notes: [
      {
        type: 'missing',
        ids: ['a1', 'b2'],
      },
      {
        type: 'older',
        ids: ['a1'],
      },
      {
        type: 'unreadable',
        ids: ['a1'],
      },
      {
        type: 'newer',
        ids: ['a1'],
      },
      {
        type: 'removedChanged',
        ids: ['a1'],
      },
      {
        type: 'lost',
        ids: ['c3'],
      },
      {
        type: 'back',
        ids: ['e1', 'e2'],
      },
    ],
  }),
  moving: line({ type: 'synced' }, {
    old: { type: 's3', address: 'https://s3.example.org/vaults' },
    waiting: ['a1', 'b2'],
  }),
  allMoved: line({ type: 'synced' }, {
    old: { type: 's3', address: 'https://s3.example.org/vaults' },
  }),
  newPassword: line({ type: 'synced' }, { newPassword: true }),
  newKit: line({ type: 'synced' }, { newKit: true }),
  ...Object.fromEntries(reasons.map(why => [
    why,
    line({ type: 'paused', why }),
  ])),
}

const names = [
  'GitHub',
  'Bank',
  'Old forum',
  'Router',
  'Mail',
  'Shop',
]
export function going(how: GoingView['how'] | 'mixed'): GoingView[] {
  return names.map((name, index) => ({
    entry: {
      id: `${index}`,
      kind: 'password',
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
      period: null,
      changed: null,
    } satisfies EntryView,
    how: how === 'mixed'
      ? index % 2
        ? 'erased'
        : 'trashed'
      : how,
  }))
}

const DAY = 24 * 3_600_000
function device(id: string, name: string | null, more: Partial<DeviceView> = {}): DeviceView {
  return {
    id,
    name,
    isThis: false,
    isRemoved: false,
    addedAt: Date.now() - 100 * DAY,
    seenAt: Date.now() - 3 * 3_600_000 - 1000,
    addedBy: null,
    lostAdder: null,
    old: { password: false, kit: false },
    ...more,
  }
}
export const devices: DeviceView[] = [
  device('a1', 'Chrome on Linux', { isThis: true }),
  device('b2', 'Chrome on Windows', {
    addedBy: 'a1',
    old: { password: true, kit: false },
  }),
  device('c3', 'Old laptop', { addedBy: 'b2', seenAt: Date.now() - 45 * DAY }),
  device('d4', null, { addedBy: 'c3', old: null }),
  device('e5', 'Tablet', { addedBy: 'f6', lostAdder: 'unknown' }),
]
export const followers: FollowerView[] = [
  { id: 'b2', name: 'Chrome on Windows', isWaiting: true },
  { id: 'c3', name: 'Old laptop', isWaiting: false },
]
export const removals: Record<string, RemovedDevicesView> = {
  removed: {
    names: ['Tablet'],
    changed: [],
    unread: [],
  },
  changed: {
    names: ['Tablet', 'Old phone'],
    changed: ['Tablet'],
    unread: [],
  },
  unread: {
    names: ['Tablet'],
    changed: [],
    unread: ['Tablet'],
  },
}
