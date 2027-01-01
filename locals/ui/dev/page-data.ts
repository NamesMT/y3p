import type { HistoryField } from '@y3p/core'
import type { ChangedField, DraftView, EntryView, FormValues, VaultView, VersionView } from '../src/index'

// Invented data for the full page.

const DAY = 24 * 60 * 60 * 1000
const now = Date.now()
const exportedAt = now - 2 * DAY

export const vaults: VaultView[] = [
  {
    number: 1,
    name: 'Personal',
    open: true,
    readOnly: false,
    removed: false,
    backup: { state: 'fine', exportedAt },
    trashDue: 1,
  },
  {
    number: 2,
    name: null,
    open: false,
    readOnly: false,
    removed: false,
    backup: { state: 'none', kitSaved: true },
    trashDue: 0,
  },
]

/** An entry with its secrets, which the real app asks the core for. */
export interface Entry {
  vault: number
  view: EntryView
  values: FormValues
  versions: { field: HistoryField, versions: (VersionView & { text: string })[] }[]
}

let last = 0
export const newId = () => String(++last).padStart(32, '0')

export function version(text: string, daysAgo: number, device: string, more: Partial<VersionView> = {}): VersionView & { text: string } {
  return {
    id: newId(),
    text,
    at: now - daysAgo * DAY,
    device,
    otp: null,
    current: false,
    conflicting: false,
    goesNext: false,
    unreadable: false,
    locked: false,
    ...more,
  }
}

function entry(kind: 'code' | 'password' | 'token', name: string, account: string, icon: string | null, hue: number | null, more: Partial<EntryView> = {}, notes = '', vault = 1): Entry {
  const secret = { code: 'JBSWY3DPEHPK3PXP', password: 'mock-Password-41', token: 'mock_token_7f3a' }[kind]
  const view: EntryView = {
    id: newId(),
    kind,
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
    period: kind === 'code'
      ? 30
      : null,
    changed: { at: now - 45 * DAY, device: 'Laptop' },
    ...more,
  }
  const field = ({ code: 'otp', password: 'password', token: 'token' } as const)[kind]
  const otp = { algorithm: 'sha1', digits: 6, period: 30 } as const
  return {
    vault,
    view,
    values: {
      name,
      account,
      secret,
      ...otp,
      websites: view.websites,
      expiresOn: view.expiresOn,
      icon,
      hue,
      notes,
      recoveryCodes: view.hasRecoveryCodes
        ? 'kx4pd-91mzt\nw7rqn-c5h2e\n8vbta-3yjgs'
        : '',
    },
    versions: [
      {
        field,
        versions: [
          version(secret, 45, 'Laptop', {
            current: true,
            conflicting: view.conflicts.length > 0,
            otp: kind === 'code'
              ? otp
              : null,
          }),
          version(`old-${secret}`, 85, 'Home PC', {
            conflicting: view.conflicts.length > 0,
            otp: kind === 'code'
              ? { ...otp, digits: 8 }
              : null,
          }),
          version(`older-${secret}`, 400, 'Home PC', {
            otp: kind === 'code'
              ? otp
              : null,
          }),
        ],
      },
      {
        field: 'notes',
        versions: notes
          ? [
              version(notes, 45, 'Laptop', { current: true }),
            ]
          : [],
      },
    ],
  }
}

const site = (address: string, subdomains = false) => ({ address: `https://${address}`, subdomains })

export function entries(): Entry[] {
  return [
    entry('code', 'GitHub', 'alex@example.com', 'code', null, {
      websites: [
        site('github.com'),
      ],
      hasRecoveryCodes: true,
    }, 'The spare key is in the safe.\nAsk Mai for it.'),
    entry('code', 'Google', 'alex@example.com', null, 261, {
      websites: [
        site('accounts.google.com'),
      ],
    }),
    entry('code', 'Cloudflare', 'alex@example.com', 'cloud', 42, {
      websites: [
        site('dash.cloudflare.com'),
      ],
      hasRecoveryCodes: true,
    }),
    entry('code', 'Discord', 'alex', 'chat', 306, {
      websites: [
        site('discord.com'),
      ],
    }),
    // With spaces, as another program may have written it
    entry('code', 'npm ', ' alex-dev', 'box', 87, {
      websites: [
        site('npmjs.com', true),
      ],
    }),
    entry('code', 'My bank', 'alex', 'bank', 261, {
      websites: [
        site('bank.example'),
      ],
      conflicts: ['otp'],
    }),
    entry('code', 'From the future', 'alex', null, 145, { canEdit: false }),
    entry('password', 'GitHub', 'alex@example.com', 'code', null, {
      websites: [
        site('github.com'),
      ],
    }),
    entry('password', 'Google', 'alex@example.com', null, 261, {
      codeBeside: true,
      websites: [
        site('accounts.google.com'),
      ],
    }),
    entry('password', 'Home router', 'admin', 'home', 185),
    entry('token', 'Home Assistant', 'Long-lived', null, 185),
    entry('token', 'npm publish', 'CI', 'box', 15, { expiresOn: 20878 }),
    entry('code', 'Old shop', 'alex@example.com', 'cart', 145, { inTrashSince: now - 31 * DAY }),
    entry('password', 'Old forum', 'alex', null, 15, { inTrashSince: now - 3 * DAY }),
    entry('password', 'Office Wi-Fi', 'staff', 'globe', 185, {}, '', 2),
  ]
}

export const drafts: DraftView[] = [
  {
    id: 'a',
    kind: 'password',
    name: 'GitHub',
    isNew: false,
    entry: null,
    at: now - 60_000,
    opens: true,
  },
  {
    id: 'b',
    kind: null,
    name: '',
    isNew: false,
    entry: null,
    at: null,
    opens: false,
  },
]

/** What another tab saved in the meantime. */
export const changedElsewhere: ChangedField[] = [
  { key: 'account', mine: 'alex', theirs: 'alex.work@example.com' },
  { key: 'secret', mine: 'my-new-password', theirs: 'their-new-password' },
  {
    key: 'websites',
    mine: [
      site('github.com'),
    ],
    theirs: [
      site('github.com', true),
      site('gist.github.com'),
    ],
  },
]
