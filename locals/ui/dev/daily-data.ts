import type { BackupView, EntryView, PopupProblem, VaultView } from '../src/index'

// Invented data for `daily.html`.

const none: BackupView = { state: 'none', kitSaved: false }
const fine: BackupView = { state: 'fine', exportedAt: 0 }

function vault(number: number, name: string | null, more: Partial<VaultView> = {}): VaultView {
  return {
    number,
    name,
    open: name !== null,
    readOnly: false,
    removed: false,
    backup: fine,
    trashDue: 0,
    ...more,
  }
}

function entry(name: string, account: string | null, icon: string | null, hue: number | null, more: Partial<EntryView> = {}): EntryView {
  return {
    id: '',
    kind: 'code',
    name,
    account,
    icon,
    hue,
    websites: [],
    expiresOn: null,
    inTrashSince: null,
    conflicts: [],
    canEdit: true,
    locked: false,
    partlyLocked: false,
    sealed: [],
    period: more.kind
      ? null
      : 30,
    changed: null,
    ...more,
  }
}
/** Each with its place as its id */
const withIds = (entries: EntryView[]) => entries.map((entry, i) => ({ ...entry, id: `e${i}` }))
const on = (...hosts: string[]) => hosts.map(host => ({ address: `https://${host}`, subdomains: false }))

const password = { kind: 'password' as const }
const token = { kind: 'token' as const }

const entries = withIds([
  entry('GitHub', 'alex@example.com', 'code', null, {
    websites: on('github.com'),
  }),
  entry('Google', 'alex@example.com', null, 261, {
    websites: on('accounts.google.com'),
  }),
  entry('Google', 'alex+studio@example.com', null, 261, {
    websites: on('accounts.google.com'),
  }),
  entry('Cloudflare', 'alex@example.com', 'cloud', 42, { period: 60 }),
  entry('Discord', 'alex', 'chat', 306),
  entry('npm', 'alex-dev', 'box', 87),
  entry('Proton', 'alex@example.com', 'mail', null),
  entry('My bank', 'alex', 'bank', 261),
  entry('Dropbox', 'alex@example.com', 'box', 185),
  entry('Reddit', 'alex_r', null, 15),
  entry('Figma', 'alex@example.com', 'star', 145),
  entry('GitLab', 'alex', null, 306),
  entry('GitHub', 'alex@example.com', 'code', null, {
    ...password,
    websites: on('github.com'),
  }),
  entry('Home router', 'admin', 'home', 185, password),
  entry('Shared notes', null, '📝', 87, password),
  entry('Home Assistant', 'long-lived', 'home', 185, token),
  entry('npm publish', 'ci', 'box', 15, { ...token, expiresOn: 20_513 }),
])

/** Two of them with the extra lock */
const locked = entries.map((entry): EntryView => ({
  e0: {
    ...entry,
    locked: true,
    sealed: ['otp' as const],
  },
  e7: {
    ...entry,
    locked: true,
    sealed: ['otp' as const],
  },
  e12: {
    ...entry,
    locked: true,
    sealed: ['password' as const],
  },
}[entry.id] ?? entry))

const strange = withIds([
  entry('Ngân hàng Đông Á', 'chị Ánh', null, 145),
  entry('البنك الوطني', 'ليلى@example.com', null, 185),
  entry('<img src=x onerror=alert(1)>', '<b>alex</b>', null, 15),
  entry('Family', 'home', '👨‍👩‍👧‍👦', 87),
  // A symbol of a later version, and no name
  entry('', 'nameless@example.com', 'rocket', 42),
  // The format allows an empty text as the icon.
  entry('Library', null, '', 261),
])

const long = withIds([
  entry('GitHub · Operations Europe', 'alexandra.chen+release@example.org', 'code', null, {
    websites: on('github.com'),
  }),
  entry('Averyveryverylongnamewithoutanyplacetobreakitanywhereinit', `${'long.'.repeat(24)}account@example.org`, null, 306, { period: 60 }),
])

const many = withIds(Array.from({ length: 1000 }, (_, i) =>
  entry(`Entry ${i + 1}`, `alex+${i % 7}@example.com`, i % 3
    ? null
    : 'cloud', (i * 37) % 360, i === 500
    ? {
        websites: on('github.com'),
      }
    : {})))

const personal = vault(1, 'Personal')
const work = vault(2, 'Work')
const both = [personal, work]

export interface State {
  vaults: VaultView[]
  current?: number
  entries?: EntryView[]
  website?: string
  matching?: string[]
  query?: string
  problems?: PopupProblem[]
  kind?: 'code' | 'password' | 'token'
  showAll?: boolean
  /** The shown codes are those of an earlier time. */
  late?: boolean
  /** Copying fails. */
  refuses?: boolean
  /** Asks to remember the website, for the entry with this id */
  remember?: string
  otherVault?: boolean
  /** Opened by the right-click menu */
  picks?: boolean
  scanned?: 'form' | 'failed'
  wrong?: boolean
  wait?: number
  unlocking?: boolean
  /** Why unlocking failed */
  failure?: string
  passkey?: 'ready' | 'due'
  /** Asks for this entry, as if it was copied or filled. */
  asks?: 'copy' | 'fill'
}

const github = {
  entries,
  website: 'https://github.com',
  matching: ['e0', 'e12'],
}

/** What `daily.html?state=…` shows */
export const states: Record<string, State> = {
  'list': {
    vaults: [
      { ...personal, backup: none },
      work,
    ],
    ...github,
  },
  'plain': {
    vaults: [personal],
    entries,
  },
  'shown': { vaults: both, ...github, showAll: true },
  'late': {
    vaults: both,
    ...github,
    showAll: true,
    late: true,
  },
  'copy-refused': {
    vaults: both,
    ...github,
    query: 'git',
    refuses: true,
  },
  'long-address': {
    vaults: both,
    entries: long,
    website: 'https://login.development.western-region.engineering.example.org:8443',
    matching: ['e0'],
  },
  'passwords': { vaults: both, ...github, kind: 'password' },
  'tokens': { vaults: both, entries, kind: 'token' },
  'empty': {
    vaults: [
      { ...personal, backup: none },
      work,
    ],
    entries: [],
  },
  'read-only': {
    vaults: [
      { ...personal, readOnly: true },
    ],
    entries: [],
  },
  'none': { vaults: both, entries, query: 'maps' },
  'behind': {
    vaults: [
      {
        ...personal,
        backup: {
          state: 'behind',
          entries: 3,
          others: 0,
          exportedAt: 0,
        },
      },
    ],
    entries,
  },
  'names': {
    vaults: [
      vault(1, 'Nhà của tôi'),
      vault(2, 'المنزل'),
    ],
    entries: strange,
  },
  'long': {
    vaults: [
      vault(1, 'The vault of everybody who works in the workshop'),
      work,
    ],
    entries: long,
    website: 'https://github.com',
    matching: ['e0'],
    showAll: true,
  },
  'many': {
    vaults: both,
    entries: many,
    website: 'https://github.com',
    matching: ['e500'],
  },
  'page-changed': {
    vaults: both,
    entries,
    query: 'git',
    problems: [
      { type: 'pageChanged' },
    ],
  },
  'filling-problems': {
    vaults: both,
    entries,
    problems: [
      { type: 'noAnswer' },
      { type: 'noField' },
      { type: 'nothingForPage' },
      { type: 'closedPage' },
      { type: 'notSecure' },
      { type: 'otherPart', address: 'https://login.other.example' },
      { type: 'noAccess' },
    ],
  },
  'other-problems': {
    vaults: both,
    entries,
    problems: [
      { type: 'mayBeRemoved' },
      { type: 'notCleared' },
      { type: 'noSecondCopy' },
      { type: 'oldPasswordOpens' },
      { type: 'onlyHere' },
    ],
  },
  'other-vault': {
    vaults: both,
    entries,
    website: 'https://signin.example.com',
    otherVault: true,
  },
  'choose-to-fill': { vaults: both, ...github, picks: true },
  'choose-another': {
    vaults: both,
    entries,
    website: 'https://github.com.login.example:8443',
    picks: true,
    remember: 'e0',
  },
  'choose-new': {
    vaults: both,
    entries,
    website: 'https://bank.example',
    picks: true,
    remember: 'e7',
  },
  'remember': {
    vaults: both,
    entries,
    website: 'https://bank.example',
    remember: 'e7',
  },
  'remember-other': {
    vaults: both,
    entries,
    website: 'https://github.com.login.example:8443',
    remember: 'e0',
  },
  'scanned': {
    vaults: [personal],
    entries,
    website: 'https://github.com',
    scanned: 'form',
  },
  'scanned-failed': {
    vaults: both,
    entries,
    website: 'https://github.com',
    scanned: 'failed',
  },
  'extra-lock': {
    vaults: both,
    ...github,
    entries: locked,
    showAll: true,
  },
  'extra-lock-passwords': {
    vaults: both,
    ...github,
    entries: locked,
    kind: 'password',
  },
  'extra-lock-copy': {
    vaults: both,
    ...github,
    entries: locked,
    asks: 'copy',
  },
  'extra-lock-fill': {
    vaults: both,
    ...github,
    entries: locked,
    asks: 'fill',
  },
  'extra-lock-damaged': {
    vaults: both,
    entries: locked,
    problems: [
      { type: 'unreadable', field: 'otp', name: 'GitHub' },
    ],
  },
  'locked': {
    vaults: [
      vault(1, null),
    ],
    entries,
  },
  'locked-passkey': {
    vaults: [
      vault(1, null),
    ],
    passkey: 'ready',
    entries,
  },
  'locked-passkey-due': {
    vaults: [
      vault(1, null),
    ],
    passkey: 'due',
    entries,
  },
  'locked-two': {
    vaults: [
      vault(1, null),
      vault(2, null),
    ],
    current: 2,
    entries,
  },
  'locked-named': {
    vaults: [
      { ...personal, open: false },
      { ...work, open: false },
      vault(3, null),
    ],
    current: 2,
    entries,
  },
  'locked-wrong': {
    vaults: [
      vault(1, null),
      vault(2, null),
    ],
    current: 2,
    wrong: true,
    wait: 8,
    entries,
  },
  'locked-failed': {
    vaults: [
      vault(1, null),
    ],
    failure: 'Another y3p page is using this vault. Close it, or try again in a moment.',
    entries,
  },
  'no-vault': { vaults: [] },
  'unlocking': {
    vaults: [
      vault(1, null),
    ],
    unlocking: true,
    entries,
  },
}
