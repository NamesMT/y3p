import type { BackupView, SyncView, VaultView } from '@local/ui'
import { expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import { keepNewVaults, missingCopy } from './web'

const at = 1000
const none: BackupView = { state: 'none', kitSaved: false }
const withKit: BackupView = { state: 'none', kitSaved: true }

function vault(backup: BackupView, sync?: { at: number | null, isElsewhere: boolean }): VaultView {
  return {
    number: 1,
    name: 'Personal',
    open: true,
    readOnly: false,
    removed: false,
    backup,
    trashDue: 0,
    sync: sync && {
      type: 'server',
      address: 'https://y3p.example.org',
      state: { type: 'synced' },
      isBusy: false,
      newPassword: false,
      newKit: false,
      notes: [],
      device: { name: 'Laptop', isTaken: false },
      devices: {},
      old: null,
      waiting: [],
      ...sync,
    } satisfies SyncView,
  }
}

it.each<[string, VaultView, ReturnType<typeof missingCopy>]>([
  [
    'a new vault',
    vault(none),
    'copy',
  ],
  [
    'a kit alone, which has no entries',
    vault(withKit),
    'copy',
  ],
  [
    'a file that may be empty',
    vault({ state: 'unknown', exportedAt: at }),
    'copy',
  ],
  [
    'a checked backup',
    vault({ state: 'fine', exportedAt: at }),
    null,
  ],
  // The line about the backup says how many are missing.
  [
    'a checked backup that lacks new entries',
    vault({
      state: 'behind',
      entries: 2,
      others: 0,
      exportedAt: at,
    }),
    null,
  ],
  [
    'a synced copy that the kit opens',
    vault({ state: 'synced', at }, { at, isElsewhere: false }),
    null,
  ],
  [
    'a sync that has never ended',
    vault(none, { at: null, isElsewhere: false }),
    'copy',
  ],
  [
    'a joined vault before its first sync',
    vault(none, { at: null, isElsewhere: true }),
    'copy',
  ],
  [
    'a synced vault on another device',
    vault(none, { at, isElsewhere: true }),
    null,
  ],
  [
    'a synced vault that only this device can open',
    vault(none, { at, isElsewhere: false }),
    'kit',
  ],
  [
    'a synced vault whose copy is older than the kit',
    vault(withKit, { at, isElsewhere: false }),
    'copy',
  ],
])('knows whether a deleted vault could come back: %s', (_, view, missing) => {
  expect(missingCopy(view)).toBe(missing)
})

it('asks the browser to keep each new vault, but not again at every start', async () => {
  const isReady = ref(false)
  const views = ref<VaultView[]>([])
  const persist = vi.fn(async () => false)
  keepNewVaults({ isReady, views }, persist)
  views.value = [
    vault(none),
  ]
  await nextTick()
  isReady.value = true
  await nextTick()
  expect(persist).not.toHaveBeenCalled()
  views.value = [
    vault(none),
    {
      ...vault(none),
      number: 2,
    },
  ]
  await nextTick()
  expect(persist).toHaveBeenCalledOnce()
  views.value = [
    vault(none),
    {
      ...vault(none),
      number: 2,
      removed: true,
    },
  ]
  await nextTick()
  views.value = [
    {
      ...vault(none),
      open: false,
    },
  ]
  await nextTick()
  expect(persist).toHaveBeenCalledOnce()
})
