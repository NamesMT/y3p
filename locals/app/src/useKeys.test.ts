import type { NewKitView, VaultView } from '@local/ui'
import type { Fresh } from './store/second'
import type { BackupStep } from './useBackup'
import type { KeysStep } from './useKeys'
import type { VaultProblem, Vaults } from './vault/client'
import { beforeEach, expect, it, onTestFinished, vi } from 'vitest'
import { computed, effectScope, nextTick, ref, shallowRef } from 'vue'
import { sayAsleep } from './session/locking'
import { useKeys } from './useKeys'
import { VaultError } from './vault/protocol'

const toasts = vi.hoisted((): string[] => [])
vi.mock('@local/ui', () => ({
  toast: (text: string) => toasts.push(text),
  vaultName: ({ name, number }: VaultView) => name ?? `Vault 0${number}`,
}))
vi.stubGlobal('addEventListener', () => {})
vi.stubGlobal('removeEventListener', () => {})

function vault(number: number, changes: Partial<VaultView> = {}): VaultView {
  return {
    number,
    name: `Name ${number}`,
    open: true,
    readOnly: false,
    removed: false,
    backup: { state: 'none', kitSaved: false },
    trashDue: 0,
    ...changes,
  }
}

function newKit(): NewKitView {
  return {
    id: 'NEW1',
    kind: 'normal',
    code: 'AAAAA-BBBBB',
    drawing: {
      size: 2,
      dark: new Uint8Array(4).fill(1),
    },
  }
}

/** The vaults and the backups of a page, as far as `useKeys` knows them. */
function setUp(...given: VaultView[]) {
  const views = ref(given)
  const problems = ref<VaultProblem[]>([])
  const run = vi.fn<(number: number, name: string, ...args: unknown[]) => Promise<unknown>>()
  const calls = {
    run,
    checkPassword: vi.fn(async () => ({ type: 'right' }) as Awaited<ReturnType<Vaults['checkPassword']>>),
    create: vi.fn(async () => 1),
    copyToNewVault: vi.fn(),
    datesOf: vi.fn(async () => ({ changedAt: 5, lastBackup: null })),
    removeVault: vi.fn(async () => {}),
    removedVaults: vi.fn(async () => [] as unknown[]),
    deleteForGood: vi.fn(async () => {}),
    putBack: vi.fn(),
  }
  const backupStep = shallowRef<Partial<BackupStep> | null>(null)
  const backup = {
    step: backupStep,
    leave: vi.fn(() => backupStep.value = null),
    startExport: vi.fn((number: number) => backupStep.value = { type: 'export', number }),
    compareWhenOpen: vi.fn(),
  }
  const entries = ref([
    { inTrashSince: null },
    { inTrashSince: 3 },
  ])
  /** Of vault 2, made from vault 1 */
  const fresh = ref<Fresh | null>(null)
  const step = shallowRef<KeysStep | null>(null)
  const show = vi.fn()
  const scope = effectScope(true)
  onTestFinished(() => scope.stop())
  const keys = scope.run(() => useKeys({
    views,
    problems,
    kit: () => ref({ id: 'OLD1', kind: 'normal', createdAt: 1 }),
    entries: () => entries,
    fresh: (number: number) => computed(() => number === 2
      ? fresh.value
      : null),
    ...calls,
  } as unknown as Vaults, {
    withAll: (_, __, run) => run(),
  }, step, backup as never, show))!
  function change(number: number, changes: Partial<VaultView>) {
    views.value = views.value.map(view => view.number === number
      ? {
          ...view,
          ...changes,
        }
      : view)
  }
  return {
    keys,
    step,
    show,
    backup,
    calls,
    change,
    views,
    problems,
    entries,
    fresh,
  }
}

const FRESH: Fresh = {
  from: 1,
  storage: null,
  mark: new Uint8Array([7]),
  ids: ['aa', 'bb', 'cc'],
  done: ['bb'],
  refused: 0,
  hasUnknown: false,
}

beforeEach(() => void (toasts.length = 0))

/** A vault that was copied, with what is only in the old one. `now` can change later. */
async function copiedPage(refused: unknown[] = [], hasUnknown = false) {
  const page = setUp(vault(1), vault(2))
  const now = {
    drafts: 0,
    newer: { entries: [] as unknown[], others: 0, hasUnknown: false } as unknown,
  }
  page.calls.run.mockImplementation(async (_, name) => {
    if (name === 'listDrafts')
      return Array.from({ length: now.drafts })
    if (name === 'changedSince' && now.newer)
      return now.newer
    throw new VaultError('Busy')
  })
  page.calls.copyToNewVault.mockImplementation(async () => ({
    number: 2,
    copied: 1,
    refused,
    conflicts: [],
    hasUnknown,
    mark: new Uint8Array([7]),
  }))
  const copy = async () => {
    await page.keys.startCopy(1)
    await page.keys.makeCopy({ name: 'New', password: 'invented words', withTrash: true })
  }
  return { ...page, now, copy }
}

async function shownKit(page: ReturnType<typeof setUp>) {
  const kit = newKit()
  page.calls.run.mockResolvedValueOnce({ kit, deleted: 0 })
  page.keys.startKit(1)
  await page.keys.checkOwner('invented words')
  await page.keys.makeKit('normal')
  expect(page.step.value).toMatchObject({
    type: 'showKit',
    kit: { id: 'NEW1' },
  })
  return kit
}

it('keeps a new kit until it is confirmed, then wipes it and goes on to the backup', async () => {
  const page = setUp(vault(1))
  const kit = await shownKit(page)
  page.keys.toStep('checkKit')
  page.keys.toStep('showKit')
  page.keys.toStep('skipKit')
  page.keys.toStep('checkKit')
  expect([...kit.drawing.dark]).toEqual([1, 1, 1, 1])
  page.calls.run.mockResolvedValueOnce(undefined)
  await page.keys.confirmKit()
  expect(page.calls.run).toHaveBeenLastCalledWith(1, 'confirmKit', 'NEW1')
  expect([...kit.drawing.dark]).toEqual([0, 0, 0, 0])
  expect(page.step.value).toBe(null)
  expect(page.backup.startExport).toHaveBeenCalledWith(1)
})

it('wipes a kit at once when its vault locks or the page is left, and says that another one is needed', async () => {
  const page = setUp(vault(1), vault(2))
  const kit = await shownKit(page)
  page.change(2, { open: false })
  expect(page.step.value).not.toBe(null)
  page.change(1, { open: false, name: null })
  expect(page.step.value).toBe(null)
  expect([...kit.drawing.dark]).toEqual([0, 0, 0, 0])
  expect(toasts).toEqual([
    expect.stringContaining('Vault 01 was locked before you confirmed its new recovery kit.'),
  ])

  page.change(1, { open: true })
  const other = await shownKit(page)
  page.keys.leave()
  expect([...other.drawing.dark]).toEqual([0, 0, 0, 0])
})

it('wipes a kit that comes after the vault was locked', async () => {
  const page = setUp(vault(1))
  const kit = newKit()
  const { promise, resolve } = Promise.withResolvers<unknown>()
  page.calls.run.mockReturnValueOnce(promise)
  page.keys.startKit(1)
  await page.keys.checkOwner('invented words')
  const making = page.keys.makeKit('normal')
  page.change(1, { open: false })
  resolve({ kit, deleted: 0 })
  await making
  expect(page.step.value).toBe(null)
  expect([...kit.drawing.dark]).toEqual([0, 0, 0, 0])
  expect(toasts).toHaveLength(1)
})

it('lets the user make another kit if the answer got lost, and says what became of the old one', async () => {
  const page = setUp(vault(1, {
    backup: { state: 'fine', exportedAt: 1 },
  }))
  page.keys.startKit(1)
  await page.keys.checkOwner('invented words')
  expect(page.step.value).toMatchObject({
    type: 'changeKit',
    kit: { id: 'OLD1' },
    result: null,
  })
  page.calls.run.mockRejectedValueOnce(new VaultError('NotKnown'))
  await page.keys.makeKit('strict')
  expect(page.keys.problem.value).toContain('Kit OLD1 may have stopped working')
  expect(page.step.value?.type).toBe('changeKit')
  page.calls.run.mockResolvedValueOnce({
    kit: newKit(),
    deleted: 2,
  })
  await page.keys.makeKit('strict')
  // Not saved
  page.keys.skipKit()
  expect(page.step.value).toMatchObject({
    type: 'changeKit',
    kit: { id: 'OLD1' },
    result: { deleted: 2 },
    isSaved: false,
  })
  page.keys.endKitChange()
  expect(page.step.value).toBe(null)
  expect(page.backup.startExport).not.toHaveBeenCalled()
})

it('drops a kit that another page has replaced, but keeps one that could not be confirmed', async () => {
  const page = setUp(vault(1))
  const kit = await shownKit(page)
  page.keys.toStep('checkKit')
  page.calls.run.mockRejectedValueOnce(new VaultError('NotKnown'))
  await page.keys.confirmKit()
  expect(page.step.value).toMatchObject({
    type: 'checkKit',
    kit: { id: 'NEW1' },
  })
  expect(page.keys.problem.value).toContain('Confirm again')
  page.calls.run.mockRejectedValueOnce(new VaultError('Changed'))
  await page.keys.confirmKit()
  expect(page.step.value).toMatchObject({ type: 'chooseKit', kit: null })
  expect([...kit.drawing.dark]).toEqual([0, 0, 0, 0])
  expect(page.keys.problem.value).toContain('newer kit')
})

it('goes from the first vault over its kit to the one for passwords, also if the first one locks', async () => {
  for (const how of ['skip', 'lock']) {
    const page = setUp(vault(1))
    page.keys.startCreating('first')
    await page.keys.create({
      name: 'Name 1',
      device: 'Laptop',
      password: 'invented words',
      separate: true,
    })
    expect(page.show).toHaveBeenCalledWith(1)
    expect(page.step.value).toMatchObject({ type: 'chooseKit', isFirst: true })
    if (how === 'skip') {
      page.keys.toStep('skipKit')
      page.keys.skipKit()
    }
    else {
      page.change(1, { open: false })
    }
    expect(page.step.value).toEqual({ type: 'create', kind: 'passwords', device: 'Laptop' })
    page.keys.leave()
    expect(page.step.value).toBe(null)
  }
})

it('goes on to what is left to do after kit and backup of the new vault', async () => {
  const page = setUp(vault(1), vault(2))
  const drafts = (count: number) => page.calls.run.mockResolvedValueOnce(Array.from({ length: count }))
  drafts(2)
  await page.keys.startCopy(1)
  expect(page.step.value).toMatchObject({ type: 'copy', drafts: 2, made: null })
  const typed = { name: 'New', password: 'invented words', withTrash: true }
  page.calls.copyToNewVault.mockRejectedValueOnce(new VaultError('OldPassword'))
  await page.keys.makeCopy(typed)
  expect(page.step.value).toMatchObject({ isOldPassword: true })
  page.calls.copyToNewVault.mockResolvedValueOnce({
    number: 2,
    copied: 1,
    refused: [],
    conflicts: [],
    hasUnknown: false,
    mark: new Uint8Array([7]),
  })
  drafts(2)
  page.calls.run.mockResolvedValueOnce({ entries: [], others: 0 })
  await page.keys.makeCopy(typed)
  await vi.waitFor(() => expect(page.calls.run).toHaveBeenLastCalledWith(1, 'changedSince', new Uint8Array([7])))
  expect(page.keys.copied.value).toMatchObject({
    name: 'New',
    drafts: 2,
    hasKit: false,
    isBackedUp: false,
  })

  page.keys.backUpCopy()
  expect(page.step.value).toMatchObject({ type: 'chooseKit', number: 2 })
  page.calls.run.mockResolvedValueOnce({
    kit: newKit(),
    deleted: 0,
  })
  await page.keys.makeKit('normal')
  page.calls.run.mockResolvedValueOnce(undefined)
  await page.keys.confirmKit()
  await nextTick()
  expect(page.step.value).toBe(null)
  expect(page.backup.startExport).toHaveBeenCalledWith(2)
  page.change(2, {
    backup: { state: 'fine', exportedAt: 1 },
  })
  page.calls.run.mockImplementation(async (_, name) => name === 'listDrafts'
    ? []
    : { entries: [], others: 0 })
  page.fresh.value = FRESH
  page.backup.leave()
  await vi.waitFor(() => expect(page.keys.fresh.value).toMatchObject({
    left: { drafts: 0, others: 0 },
  }))
  expect(page.step.value).toMatchObject({ type: 'fresh', number: 2, shows: 'guide' })

  await page.keys.removeOld()
  await vi.waitFor(() => expect(page.step.value).toMatchObject({ type: 'remove', next: 2 }))
  await page.keys.remove()
  expect(page.calls.removeVault).toHaveBeenCalledWith(1)
  expect(page.show).toHaveBeenLastCalledWith(2)
})

it.each(['with the copy', 'later'])('never lets the old vault go if something for a later version is only there, found %s', async (when) => {
  const page = await copiedPage([], when === 'with the copy')
  page.change(2, {
    backup: { state: 'fine', exportedAt: 1 },
  })
  await page.copy()
  page.now.newer = { entries: [], others: 0, hasUnknown: true }
  page.entries.value = [...page.entries.value]
  await vi.waitFor(() => expect(page.keys.copied.value).toMatchObject({ isBackedUp: true, hasUnknown: true, isWhole: false }))
  expect(page.step.value).toMatchObject({ type: 'copy' })
  page.change(1, { open: false })
  expect(toasts).toEqual([
    expect.stringMatching(/needs a newer version of y3p\. Keep the original$/),
  ])
})

it('shows what came of a backup that can only be read', async () => {
  const page = setUp(vault(2))
  const entry = { name: 'Of a later version' }
  page.keys.showCopied({ vault: 'Home', savedAt: 1, contents: {} } as never, {
    number: 2,
    name: 'New',
    copied: 1,
    refused: [entry],
    conflicts: [],
    hasUnknown: false,
    mark: null,
  } as never)
  expect(page.show).toHaveBeenLastCalledWith(2)
  expect(page.keys.copied.value).toMatchObject({
    name: 'New',
    copied: 1,
    refused: [entry],
    isWhole: false,
  })
  page.keys.backUpCopy()
  expect(page.step.value).toMatchObject({ type: 'ask', number: 2 })
})

it('does not say that nothing changed when deleting has begun', async () => {
  const page = setUp(vault(1))
  const removed = {
    number: 3,
    name: null,
    removedAt: 1,
    changedAt: 1,
    lastBackup: null,
    inUse: false,
  }
  page.calls.removedVaults.mockResolvedValueOnce([removed])
  await page.keys.showRemoved()
  page.calls.deleteForGood.mockRejectedValueOnce(new VaultError('Busy'))
  page.calls.removedVaults.mockResolvedValueOnce([removed])
  await page.keys.deleteForGood(3)
  await vi.waitFor(() => expect(page.keys.problem.value).toContain('Another y3p page'))
  page.calls.deleteForGood.mockRejectedValueOnce(new VaultError('Busy'))
  await page.keys.deleteForGood(3)
  await vi.waitFor(() => expect(toasts).toEqual([
    expect.stringContaining('is gone from the list'),
  ]))
  expect(page.keys.problem.value).toBe(undefined)
  expect(page.step.value).toEqual({ type: 'removed', vaults: [] })
})

it('compares a removed vault that is in use again', async () => {
  const page = setUp(vault(1))
  const file = new Blob(['x'])
  page.calls.removedVaults.mockResolvedValueOnce([])
  await page.keys.showRemoved()
  page.calls.putBack.mockResolvedValueOnce({ type: 'inUse', number: 1, file })
  await page.keys.putBack(3)
  expect(page.step.value).toBe(null)
  expect(page.backup.compareWhenOpen).toHaveBeenCalledWith(1, file, 'removed')
})

it('never offers to remove an old vault that has something new, whenever that came', async () => {
  const page = await copiedPage()
  page.now.drafts = 1
  await page.copy()
  await vi.waitFor(() => expect(page.keys.copied.value).toMatchObject({ drafts: 1, isWhole: false }))
  // The form was saved in another tab: it is not gone, it is an entry now.
  page.now.drafts = 0
  page.now.newer = {
    entries: [
      { id: 'a' },
    ],
    others: 0,
  }
  page.entries.value = [...page.entries.value]
  await vi.waitFor(() => expect(page.keys.copied.value).toMatchObject({
    drafts: 0,
    isWhole: false,
    newer: {
      entries: [
        { id: 'a' },
      ],
    },
  }))
  page.now.newer = { entries: [], others: 0 }
  page.entries.value = [...page.entries.value]
  await vi.waitFor(() => expect(page.keys.copied.value).toMatchObject({ isWhole: true }))

  // After the last look, and also if nobody can look
  page.fresh.value = FRESH
  page.keys.startFresh(2)
  await vi.waitFor(() => expect(page.keys.fresh.value).toMatchObject({
    left: { others: 0 },
  }))
  for (const newer of [
    { entries: [], others: 1 },
    null,
  ]) {
    page.now.newer = newer
    await page.keys.removeOld()
    expect(page.step.value?.type).toBe('fresh')
    expect(page.calls.datesOf).not.toHaveBeenCalled()
  }
})

it('says that not everything was copied, also if a vault locks', async () => {
  const page = await copiedPage([
    { id: 'a' },
    { id: 'b' },
  ])
  page.now.drafts = 1
  await page.copy()
  page.change(2, { open: false })
  expect(page.step.value).toBe(null)
  // The other vault is still open, but can lock while this is shown.
  expect(toasts).toEqual(['Not everything was copied to Vault 02: 2 entries and 1 unsaved form are only in Vault 01'])
  // While it is being copied
  page.change(2, { open: true })
  const copying = page.copy()
  await vi.waitFor(() => expect(page.step.value?.type).toBe('copy'))
  page.change(1, { open: false })
  await copying
  expect(toasts).toHaveLength(2)
  expect(toasts[1]).toBe(toasts[0])
})

it('always says why something failed in "Removed vaults", also if the list cannot be read', async () => {
  const page = setUp(vault(1))
  await page.keys.showRemoved()
  page.calls.removedVaults.mockRejectedValue(new VaultError('Busy'))
  page.calls.putBack.mockRejectedValueOnce(new VaultError('DiskFull'))
  await page.keys.putBack(3)
  await vi.waitFor(() => expect(page.keys.problem.value).toContain('No space left'))
  page.calls.deleteForGood.mockRejectedValueOnce(new VaultError('Busy'))
  await page.keys.deleteForGood(3)
  await vi.waitFor(() => expect(page.keys.problem.value).toContain('whether deleting Vault 03 has begun'))
})

it('forgets what was typed for a new vault when the computer locks', async () => {
  const page = setUp(vault(1))
  page.keys.startCreating('other')
  const before = page.keys.round.value
  const other = new BroadcastChannel('y3p')
  other.postMessage({ computer: 'locked' })
  await vi.waitFor(() => expect(page.keys.round.value).toBe(before + 1))
  // On a website, only the page itself finds out.
  sayAsleep()
  expect(page.keys.round.value).toBe(before + 2)
  expect(page.step.value?.type).toBe('create')
  other.close()
  page.keys.leave()
})

it('asks for the master password before a new kit or password, and wipes it afterwards', async () => {
  const page = setUp(vault(1), vault(2))
  const given: { password: Uint8Array }[] = []
  page.calls.run.mockImplementation(async (_, name, typed) => {
    if (name === 'newKit')
      given.push(typed as typeof given[0])
    return {
      kit: newKit(),
      deleted: 0,
    }
  })
  page.keys.startKit(1)
  expect(page.step.value).toMatchObject({ type: 'ask', next: 'kit' })
  page.calls.checkPassword.mockResolvedValueOnce({ type: 'wrong', wait: 2000 })
  await page.keys.checkOwner('other words')
  expect(page.step.value).toMatchObject({ type: 'ask' })
  expect(page.keys.problem.value).toContain('not the master password')
  await page.keys.checkOwner('invented words')
  await page.keys.makeKit('normal')
  expect(given).toEqual([
    {
      password: new TextEncoder().encode('invented words'),
    },
  ])

  // It stays for the steps of the same kit, and no longer.
  page.keys.leave()
  page.keys.startPassword(1)
  expect(page.step.value).toMatchObject({ type: 'ask', next: 'password' })
  page.keys.endAsking()
  expect(page.step.value).toBe(null)

  // Another page changed the password after it was typed here.
  page.keys.startKit(1)
  await page.keys.checkOwner('invented words')
  page.calls.run.mockRejectedValueOnce(new VaultError('WrongCredential'))
  await page.keys.makeKit('normal')
  expect(page.step.value).toMatchObject({ type: 'ask', next: 'kit' })
  expect(page.keys.problem.value).toContain('not the master password')
  page.keys.endAsking()

  // The vault was locked while the password was checked.
  const { promise, resolve } = Promise.withResolvers<{ type: 'right' }>()
  page.calls.checkPassword.mockReturnValueOnce(promise)
  page.keys.startKit(1)
  const checking = page.keys.checkOwner('invented words')
  page.change(1, { open: false })
  expect(page.step.value).toBe(null)
  // Its late answer does not take the password of a newer task.
  page.keys.startKit(2)
  await page.keys.checkOwner('other words')
  resolve({ type: 'right' })
  await checking
  expect(page.step.value).toMatchObject({ type: 'chooseKit', number: 2 })
  given.length = 0
  await page.keys.makeKit('normal')
  expect(given).toEqual([
    {
      password: new TextEncoder().encode('other words'),
    },
  ])
})

it('says what is left to do for a vault with new keys', async () => {
  const synced = (type: string) => ({
    type: 's3',
    state: { type },
    isElsewhere: false,
  }) as unknown as VaultView['sync']
  const page = setUp(vault(1, {
    sync: synced('synced'),
  }), vault(2))
  page.fresh.value = { ...FRESH, storage: 's3' }
  page.entries.value = [
    { id: 'aa', inTrashSince: null },
    { id: 'bb', inTrashSince: null },
    { id: 'cc', inTrashSince: 5 },
    { id: 'new', inTrashSince: null },
  ] as never
  const only = {
    entries: [
      { id: 'dd', name: 'Later' },
    ],
    others: 0,
    hasUnknown: false,
  }
  page.calls.run.mockImplementation(async (_, name) => name === 'listDrafts'
    ? []
    : only)
  page.keys.startFresh(2)
  await vi.waitFor(() => expect(page.keys.fresh.value?.left).toMatchObject({
    entries: [
      { id: 'dd' },
    ],
  }))
  expect(page.keys.fresh.value).toMatchObject({
    old: { name: 'Name 1', isOpen: true, storage: 's3' },
    backup: 'noKit',
    sync: 'off',
    changed: { done: 1, all: 2 },
  })

  // Something is only in the old one.
  await page.keys.removeOld()
  expect(page.step.value).toMatchObject({ type: 'fresh' })
  expect(page.calls.datesOf).not.toHaveBeenCalled()

  // A synced copy is no backup.
  page.change(2, {
    backup: { state: 'synced', at: 1 },
    sync: synced('waiting'),
  })
  expect(page.keys.fresh.value).toMatchObject({ backup: 'noBackup', sync: 'waiting' })
  page.change(2, {
    backup: { state: 'fine', exportedAt: 1 },
    sync: synced('synced'),
  })
  expect(page.keys.fresh.value).toMatchObject({ backup: 'fine', sync: 'synced' })

  // With nothing left there, the guide comes back from the page that removes it.
  page.calls.run.mockImplementation(async (_, name) => name === 'listDrafts'
    ? []
    : { entries: [], others: 0, hasUnknown: false })
  await page.keys.removeOld()
  await vi.waitFor(() => expect(page.step.value).toMatchObject({ type: 'remove', number: 1 }))
  page.keys.endRemoving()
  await nextTick()
  expect(page.step.value).toMatchObject({ type: 'fresh', number: 2 })

  // Nobody can look into a locked one, and it may still be synced.
  page.calls.run.mockRejectedValue(new Error('locked'))
  page.change(1, { open: false, sync: null })
  await nextTick()
  expect(page.keys.fresh.value).toMatchObject({
    left: null,
    old: { isOpen: false, storage: 's3' },
  })
  await page.keys.removeOld()
  page.change(1, { removed: true })
  expect(page.keys.fresh.value).toMatchObject({ old: null })

  page.calls.run.mockResolvedValue(undefined)
  await page.keys.tick('aa', true)
  expect(page.calls.run).toHaveBeenLastCalledWith(2, 'tickFresh', ['aa'], true)
  await page.keys.hideFresh()
  expect(page.calls.run).toHaveBeenLastCalledWith(2, 'endFresh')
  expect(page.step.value).toBe(null)
})
