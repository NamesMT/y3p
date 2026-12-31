import type { BackupView, CopiedVault, EntryView, KitView, LastBackupView, NewKitView, RemovedVaultView } from '@local/ui'
import type { KitKind } from '@y3p/core'
import type { ShallowRef } from 'vue'
import type { Comparison } from './backup/copies'
import type { CopiedEntries } from './keys/copy'
import type { Passkey } from './passkey'
import type { Backup, ReadOnlyPreview } from './useBackup'
import type { Locked } from './useLocked'
import type { Vaults } from './vault/client'
import type { VaultErrorCode } from './vault/protocol'
import { t } from '@local/locales'
import { toast, vaultName } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { attempts } from './attempts'
import { asked } from './keys/ask'
import { confirmText, copiedText, kitText, newVaultText, passwordText } from './keys/texts'
import { deviceName } from './page/device'
import { askForBoth, dropPasskey, makePasskey } from './passkey'
import { onComputerLock } from './session/locking'
import { toastNamed } from './toast'
import { codeOf, VaultError, wipe } from './vault/protocol'
import { vaultText } from './vaults/texts'

/** A vault that must stay open for its page. Its name as it was then: after a lock, no text may say it. */
interface OfVault {
  number: number
  name: string
}

interface KitStep extends OfVault {
  type: 'chooseKit' | 'showKit' | 'checkKit' | 'skipKit'
  /** The new one, for the only time that anybody sees it */
  kit: NewKitView | null
  /** The saved one that it replaces */
  old: KitView | null
  /** One of the steps for a new vault */
  isFirst: boolean
  /** Earlier copies that are gone because of the new kit */
  deleted: number
}

interface CopyStep extends OfVault {
  type: 'copy'
  /** A backup of the vault, to open as a separate one. Otherwise everything in the vault is copied. */
  backup: { file?: Blob, at: number | null, contents: NonNullable<Comparison['contents']> } | null
  drafts: number
  /** What the vault has got since it was copied: see `CopiedVault` */
  newer: CopiedVault['newer']
  isOldPassword: boolean
  made: OfVault & { mark: Uint8Array | null } & CopiedEntries | null
}

/** One page about keys, or about vaults as a whole, in place of everything else. */
export type KeysStep
  = | { type: 'create', kind: 'first' | 'passwords' | 'other', device: string }
  /** For the master password, before `next` */
    | OfVault & { type: 'ask', next: 'kit' | 'password' | 'passkey' }
    | KitStep
  /** `result` is there at the end. */
    | OfVault & { type: 'changeKit', kit: KitView, result: { deleted: number } | null, isSaved: boolean }
    | OfVault & { type: 'password', kit: KitView | null, result: { deleted: number | null } | null }
  /** The next click makes a passkey. */
    | OfVault & { type: 'passkey', user: string, /** One that has to be asked once more */ made?: Passkey, isSaving?: boolean }
    | CopyStep
  /** What is left to do for a vault with new keys. `list`: which secrets were changed on their websites. */
    | OfVault & { type: 'fresh', shows: 'guide' | 'list' }
  /** `next`: the vault to go to afterwards. */
    | { type: 'remove', number: number, changedAt: number, lastBackup: LastBackupView | null, next: number | null }
    | { type: 'removed', vaults: RemovedVaultView[] }

/** The steps that need the master password that was typed for them */
const NEEDS_PASSWORD = new Set<KeysStep['type'] | undefined>([
  'ask',
  'chooseKit',
  'showKit',
  'checkKit',
  'skipKit',
  'changeKit',
  'password',
  'passkey',
])

const NOTHING = { entries: [], others: 0 }

/** Only a newer version can copy the rest. */
const lacksNewer = ({ refused, hasUnknown }: CopiedEntries): boolean => refused.length > 0 || hasUnknown
/** More than entries of the old vault */
function lacksMore({ backup }: CopyStep, made: CopiedEntries): boolean {
  return backup
    ? lacksNewer(made)
    : made.hasUnknown
}

/** A synced copy is not enough: somebody else may still reach that place. */
function backupLeft({ state }: BackupView, hasKit: boolean): 'noKit' | 'noBackup' | 'behind' | 'fine' {
  if (!hasKit)
    return 'noKit'
  if (state === 'fine')
    return state
  return state === 'behind' || state === 'unknown'
    ? 'behind'
    : 'noBackup'
}

/** What the page of a step shows is gone when one of these vaults locks. */
function vaultsOf(step: KeysStep): number[] {
  switch (step.type) {
    case 'create':
    case 'remove':
    case 'removed':
      return []
    case 'copy':
      return step.made
        ? [step.number, step.made.number]
        : [step.number]
    default:
      return [step.number]
  }
}

function kitIn(step: KeysStep | null): NewKitView | null {
  return step && 'old' in step
    ? step.kit
    : null
}

/**
 * Kits, passwords, new vaults and "Removed vaults" on the full page. `show` goes to a vault, away from the
 * settings. A new kit is only in `step`: it is wiped as soon as no page shows it. `hasOther`: a page about sync is open.
 */
export function useKeys(vaults: Vaults, { withAll }: Pick<Locked, 'withAll'>, step: ShallowRef<KeysStep | null>, backup: Backup, show: (number: number) => void, hasOther: () => boolean = () => false) {
  const working = ref(false)
  /** What went wrong. A function, so that it follows the language. */
  const why = shallowRef<() => string>()
  const problem = computed(() => why.value?.())
  const { attempt, giveUp } = attempts(working, () => why.value = undefined)
  /** Ends the question of the browser about a passkey. */
  let asking = new AbortController()
  const owner = asked(vaults)

  const viewOf = (number: number) => vaults.views.value.find(view => view.number === number)
  const isOpen = (number: number) => !!viewOf(number)?.open
  const nameOf = (number: number) => vaultName(viewOf(number) ?? { number, name: null })
  /** Whether the user has confirmed the kit that works now */
  function hasKit(number: number): boolean {
    const state = viewOf(number)?.backup
    return !!state && (state.state !== 'none' || state.kitSaved)
  }
  const savedKit = (number: number) => hasKit(number)
    ? vaults.kit(number).value
    : null
  const countOf = (number: number, isInTrash: boolean) => vaults.entries(number).value.filter(({ inTrashSince }) => (inTrashSince !== null) === isInTrash).length

  function set(next: KeysStep | null): void {
    const before = kitIn(step.value)
    step.value = next
    why.value = undefined
    const isOver = !!next && 'result' in next && !!next.result
    if ((isOver || !NEEDS_PASSWORD.has(next?.type)) && !(next?.type === 'copy' && next.made))
      owner.forget()
    if (before && kitIn(next) !== before)
      before.drawing.dark.fill(0)
  }
  function leave(): void {
    asking.abort()
    giveUp()
    const now = step.value
    if (now?.type === 'passkey' && now.made && !now.isSaving)
      dropPasskey(now.made.id)
    set(null)
  }

  // At once: a frozen page may do nothing after the handler that locks.
  watch(() => !!step.value && vaultsOf(step.value).some(number => !isOpen(number)), (isLost) => {
    if (!isLost)
      return
    const now = step.value!
    // Otherwise the try says it.
    if (kitIn(now) && !working.value)
      sayLost(now as KitStep)
    if (now.type === 'copy' && now.made)
      toast(copiedText(now.made.number, now.number, now.made.refused.length + (now.newer?.entries.length ?? 0), now.drafts, lacksMore(now, now.made)))
    leave()
    createNext()
  }, { flush: 'sync' })
  // Chrome can keep a page for its back button.
  addEventListener('pagehide', leave)
  /** New when what was typed for a new vault has to go: no vault that locks clears that page. */
  const round = ref(0)
  const stopListening = onComputerLock(() => void round.value++)
  onScopeDispose(() => {
    stopListening()
    removeEventListener('pagehide', leave)
    leave()
  })

  // Recovery kits

  let afterKit: (isSaved: boolean) => void = () => {}
  function sayLost({ number }: OfVault): void {
    toast(t('keys.kitLocked', {
      vault: nameOf(number),
    }))
  }

  /** `password`: of a vault that was made just now. */
  function startKit(number: number, then: typeof afterKit, password: string | null = null): void {
    leave()
    afterKit = then
    if (password === null) {
      return set({
        type: 'ask',
        number,
        name: nameOf(number),
        next: 'kit',
      })
    }
    owner.hold(number, password)
    chooseKit(number, true)
  }

  function chooseKit(number: number, isFirst: boolean): void {
    const now = {
      number,
      name: nameOf(number),
    }
    const old = savedKit(number)
    set(old
      ? {
          ...now,
          type: 'changeKit',
          kit: old,
          result: null,
          isSaved: false,
        }
      : {
          ...now,
          type: 'chooseKit',
          kit: null,
          old: null,
          isFirst,
          deleted: 0,
        })
  }

  async function makeKit(kind: KitKind): Promise<void> {
    const now = step.value as KitStep | Extract<KeysStep, { type: 'changeKit' }>
    const { number, name } = now
    const old = now.type === 'changeKit'
      ? now.kit
      : now.old
    await attempt(() => vaults.run(number, 'newKit', owner.typed(number), kind), {
      done: ({ kit, deleted }) => set({
        type: 'showKit',
        number,
        name,
        kit,
        old,
        isFirst: now.type !== 'changeKit' && now.isFirst,
        deleted,
      }),
      failed(code) {
        if (!asksAgain(code, 'kit'))
          why.value = () => kitText(code, old?.id)
      },
      late({ kit }) {
        kit.drawing.dark.fill(0)
        sayLost(now)
      },
      lost: code => code === 'NotOpen' || code === 'NotKnown'
        ? sayLost(now)
        : toast(kitText(code, old?.id)),
    })
  }

  function endKit(isSaved: boolean): void {
    const { number, name, kit, old, deleted } = step.value as KitStep
    if (old && kit) {
      return set({
        type: 'changeKit',
        number,
        name,
        kit: old,
        result: { deleted },
        isSaved,
      })
    }
    set(null)
    if (isSaved)
      toast(t('keys.kitSavedShort'))
    if (deleted)
      toast(t('keys.copiesDeletedShort', { number: deleted }))
    afterKit(isSaved)
  }

  async function confirmKit(): Promise<void> {
    const now = step.value as KitStep
    await attempt(() => vaults.run(now.number, 'confirmKit', now.kit!.id), {
      done: () => endKit(true),
      failed(code) {
        if (code !== 'Changed') {
          why.value = () => confirmText(code)
          return
        }
        set({ ...now, type: 'chooseKit', kit: null })
        why.value = () => t('keys.kitOutdated')
      },
      late: () => toast(t('keys.kitSavedShort')),
      lost: () => sayLost(now),
    })
  }

  // The master password

  function startPassword(number: number): void {
    leave()
    set({
      type: 'ask',
      number,
      name: nameOf(number),
      next: 'password',
    })
  }

  /** Another page changed the password after it was typed here. */
  function asksAgain(code: VaultErrorCode, next: 'kit' | 'password' | 'passkey'): boolean {
    if (code !== 'WrongCredential')
      return false
    const { number, name } = step.value as OfVault
    owner.forget()
    set({ type: 'ask', number, name, next })
    why.value = () => t('plainExport.wrongPassword')
    return true
  }

  async function checkOwner(password: string): Promise<void> {
    const { number, name, next } = step.value as Extract<KeysStep, { type: 'ask' }>
    let user = ''
    await attempt(async () => {
      // Before the click that needs it: nothing may be waited for then.
      if (next === 'passkey')
        user = await vaults.passkeyUser(number)
      return await owner.check(number, password)
    }, {
      done(refused) {
        if (refused) {
          why.value = refused
          return
        }
        owner.hold(number, password)
        if (next === 'kit') {
          chooseKit(number, false)
        }
        else if (next === 'passkey') {
          set({ type: 'passkey', number, name, user })
        }
        else {
          set({
            type: 'password',
            number,
            name,
            kit: savedKit(number),
            result: null,
          })
        }
      },
      failed: code => why.value = () => passwordText(code),
    })
  }

  async function changePassword(password: string): Promise<void> {
    const now = step.value as Extract<KeysStep, { type: 'password' }>
    await attempt(() => vaults.resetPassword(now.number, toUtf8(password), owner.typed(now.number)), {
      done: ({ deleted }) => set({
        ...now,
        result: { deleted },
      }),
      failed(code) {
        if (!asksAgain(code, 'password'))
          why.value = () => passwordText(code)
      },
      late: () => toastNamed(vaults, now.number, name => t('keys.passwordChangedOf', { vault: name })),
      lost: code => toast(passwordText(code)),
    })
  }

  // Unlocking with a fingerprint or the like

  function startPasskey(number: number): void {
    leave()
    // An old password that still works is not enough.
    if (viewOf(number)?.newAccess === 'password') {
      toast(vaultText('ConfirmAccess'))
      return
    }
    set({
      type: 'ask',
      number,
      name: nameOf(number),
      next: 'passkey',
    })
  }

  /** The browser may show its question only in a click. */
  async function turnOnPasskey(): Promise<void> {
    const now = step.value as Extract<KeysStep, { type: 'passkey' }>
    const { number, user, made } = now
    asking.abort()
    const { signal } = asking = new AbortController()
    await attempt(async () => {
      const answer = made
        ? await askForBoth(made, signal)
        : await makePasskey(user, `y3p – ${vaultName({ number, name: null })}`, signal)
      if (typeof answer === 'string') {
        // The next one can be another.
        if (made && answer === 'cannot') {
          dropPasskey(made.id)
          step.value = { ...now, made: undefined }
        }
        return answer
      }
      const { secrets, ...passkey } = 'secrets' in answer
        ? answer
        : { ...made!, secrets: answer }
      if (signal.aborted) {
        wipe(secrets)
        dropPasskey(passkey.id)
        throw new VaultError('NotOpen')
      }
      if (!secrets) {
        step.value = { ...now, made: passkey }
        return 'none'
      }
      // From here on, it is too late to cancel.
      step.value = { ...now, isSaving: true }
      try {
        await vaults.run(number, 'addPasskey', owner.typed(number), passkey, secrets)
      }
      catch (error) {
        // After any other error, it may be saved.
        if (['WrongCredential', 'NotOpen', 'DiskFull'].includes(codeOf(error)))
          dropPasskey(passkey.id)
        throw error
      }
      return null
    }, {
      done(refused) {
        if (refused) {
          why.value = () => refused === 'none'
            ? t('keys.passkeyNone')
            : t('keys.passkeyCannot')
          return
        }
        set(null)
        toast(t('keys.passkeyOn'))
      },
      failed(code) {
        // Then the switch says whether it is on.
        if (code === 'NotKnown') {
          set(null)
          toast(vaultText(code))
        }
        else if (!asksAgain(code, 'passkey')) {
          step.value = { ...now, made: undefined }
          why.value = () => vaultText(code)
        }
      },
      late: refused => refused === null && toast(t('keys.passkeyOn')),
    })
  }

  /** After a new password or kit */
  const oldCopyLeft = computed(() => {
    const now = step.value
    return !!now && 'number' in now && vaults.problems.value.some(problem => problem.type === 'oldCopy' && problem.number === now.number)
  })
  async function changeOldCopy(): Promise<void> {
    const { number } = step.value as OfVault
    const say = () => {
      if (oldCopyLeft.value)
        why.value = () => t('keys.closeOthers')
    }
    await attempt(() => vaults.rewriteOldCopy(number), { done: say, failed: say })
  }

  // A vault with new keys

  const draftsOf = async (number: number) => (await vaults.run(number, 'listDrafts')).length

  async function startCopy(number: number): Promise<void> {
    const name = nameOf(number)
    await attempt(() => draftsOf(number), {
      done: drafts => set({
        type: 'copy',
        number,
        name,
        backup: null,
        drafts,
        newer: NOTHING,
        isOldPassword: false,
        made: null,
      }),
      failed: code => toast(newVaultText(code)),
    })
  }

  function startSeparate(number: number, file: Blob, { at, contents }: Comparison): void {
    leave()
    set({
      type: 'copy',
      number,
      name: nameOf(number),
      backup: { file, at, contents: contents! },
      drafts: 0,
      newer: NOTHING,
      isOldPassword: false,
      made: null,
    })
  }

  /** What came of a backup that can only be read */
  function showCopied({ vault, savedAt, contents }: ReadOnlyPreview, made: NonNullable<CopyStep['made']>): void {
    show(made.number)
    set({
      type: 'copy',
      number: made.number,
      name: vault,
      backup: { at: savedAt, contents },
      drafts: 0,
      newer: NOTHING,
      isOldPassword: false,
      made,
    })
  }

  async function makeCopy({ name, password, withTrash }: { name: string, password: string, withTrash: boolean }): Promise<void> {
    const now: CopyStep = { ...step.value as CopyStep, isOldPassword: false }
    const { number, backup } = now
    step.value = now
    await attempt(() => withAll([number], { asksFirst: true }, () => vaults.copyToNewVault(number, {
      name,
      device: deviceName(),
      password: toUtf8(password),
      withTrash,
    }, backup?.file)), {
      done(made) {
        // First: the page is about both vaults from now on.
        show(made.number)
        set({
          ...now,
          made: {
            ...made,
            name,
          },
        })
        // Its kit is next.
        owner.hold(made.number, password)
      },
      failed(code) {
        if (code === 'OldPassword')
          step.value = { ...now, isOldPassword: true }
        else
          why.value = () => newVaultText(code, !!backup)
      },
      late: made => toast(copiedText(made.number, number, made.refused.length, now.drafts, lacksMore(now, made))),
      lost: code => toast(t('keys.newNotCreated', {
        why: newVaultText(code, !!backup),
      })),
    })
  }

  /** What is only in the old vault now. First the forms: one that is saved in between then counts twice, not never. */
  async function lookAtOld({ number, drafts: before, made }: CopyStep): Promise<Pick<CopyStep, 'drafts' | 'newer' | 'made'>> {
    const drafts = await draftsOf(number).catch(() => before)
    // The call wipes what it gets.
    const newer = await vaults.run(number, 'changedSince', made!.mark!.slice()).catch(() => null)
    return {
      drafts,
      newer,
      // A sync can have brought it since.
      made: { ...made!, hasUnknown: made!.hasUnknown || !!newer?.hasUnknown },
    }
  }
  const isWhole = ({ made, drafts, newer }: CopyStep) =>
    !lacksNewer(made!) && !drafts && !!newer && !newer.entries.length && !newer.others
  let looks = 0
  // Also when the page comes back after the kit and the backup
  watch(() => {
    const now = step.value
    return now?.type === 'copy' && now.made && !now.backup
      ? vaults.entries(now.number).value
      : null
  }, async (entries) => {
    const now = step.value
    if (!entries || now?.type !== 'copy')
      return
    const look = ++looks
    const found = await lookAtOld(now)
    if (look === looks && step.value?.type === 'copy' && step.value.made?.number === now.made?.number) {
      step.value = {
        ...step.value,
        ...found,
      }
    }
  })
  const copied = computed((): CopiedVault | null => {
    const now = step.value
    if (now?.type !== 'copy' || !now.made)
      return null
    const { number, name, copied, refused, conflicts, hasUnknown } = now.made
    return {
      name,
      copied,
      refused,
      conflicts,
      hasUnknown,
      drafts: now.drafts,
      newer: now.newer,
      isWhole: isWhole(now),
      hasKit: hasKit(number),
      isBackedUp: viewOf(number)?.backup.state === 'fine',
    }
  })

  /** The page of a copy, while kit and backup of the new vault are made */
  let paused: CopyStep | Extract<KeysStep, { type: 'fresh' }> | null = null
  function backUpCopy(): void {
    const now = step.value as CopyStep
    const { number } = now.made!
    if (hasKit(number)) {
      set(null)
      backup.startExport(number)
    }
    else {
      // Typed for it a moment ago, if it was made here.
      const isKnown = owner.has(number)
      const then = (isSaved: boolean) => void (isSaved && backup.startExport(number))
      if (isKnown) {
        giveUp()
        afterKit = then
        chooseKit(number, false)
      }
      else {
        startKit(number, then)
      }
    }
    paused = now
  }
  watch(() => !step.value && !backup.step.value && !hasOther(), (isFree) => {
    const now = paused
    if (!isFree || !now)
      return
    paused = null
    if (!vaultsOf(now).every(isOpen) || (now.type === 'fresh' && !vaults.fresh(now.number).value))
      return
    // Everything is in the new vault, and safe. What is left takes days.
    if (now.type === 'copy' && !now.backup && viewOf(now.made!.number)?.backup.state === 'fine')
      startFresh(now.made!.number)
    else
      set(now)
  })

  // New keys: what is left to do

  function startFresh(number: number): void {
    leave()
    show(number)
    set({
      type: 'fresh',
      number,
      name: nameOf(number),
      shows: 'guide',
    })
  }
  const freshStep = () => step.value as Extract<KeysStep, { type: 'fresh' }>
  /** The guide comes back after `run`, which opens another page about the new vault or the old one. */
  function fromGuide(run: (number: number, old: number) => void): void {
    const now = freshStep()
    const { from } = vaults.fresh(now.number).value!
    leave()
    run(now.number, from)
    paused = now
  }
  /** What only the old vault has. `null`: it is locked, or nobody could look. */
  const left = shallowRef<{ entries: EntryView[], others: number, drafts: number, hasUnknown: boolean } | null>(null)
  const oldOf = (number: number) => viewOf(vaults.fresh(number).value?.from ?? -1)
  let freshLooks = 0
  async function lookAtLeft(number: number): Promise<typeof left.value> {
    const { from, mark } = vaults.fresh(number).value!
    // First the forms, as in `lookAtOld`
    const drafts = await draftsOf(from)
    return {
      ...await vaults.run(from, 'changedSince', mark.slice()),
      drafts,
    }
  }
  /** The vault with new keys whose guide is here, while the old one is open */
  const compared = computed(() => step.value?.type === 'fresh' && oldOf(step.value.number)?.open
    ? step.value.number
    : null)
  watch([
    compared,
    () => compared.value === null
      ? null
      : vaults.entries(vaults.fresh(compared.value).value!.from).value,
  ] as const, async ([number]) => {
    const look = ++freshLooks
    const found = number === null
      ? null
      : await lookAtLeft(number).catch(() => null)
    if (look === freshLooks)
      left.value = found
  })
  // Another page has ended it.
  watch(() => step.value?.type === 'fresh' && !vaults.fresh(step.value.number).value, isOver => isOver && leave(), { flush: 'sync' })
  const fresh = computed(() => {
    const now = step.value
    const known = now?.type === 'fresh'
      ? vaults.fresh(now.number).value
      : null
    if (!known || now?.type !== 'fresh')
      return null
    const { backup, sync = null } = viewOf(now.number)!
    const old = oldOf(now.number)
    const all = vaults.entries(now.number).value
    const [ids, done, here] = [
      known.ids,
      known.done,
      all.map(({ id }) => id),
    ].map(ids => new Set(ids)) as [Set<string>, Set<string>, Set<string>]
    const entries = all.filter(({ id, inTrashSince }) => inTrashSince === null && ids.has(id)).map(entry => ({
      ...entry,
      isDone: done.has(entry.id),
    }))
    return {
      vault: now.name,
      old: old && !old.removed
        ? {
            name: vaultName(old),
            isOpen: old.open,
            storage: old.open
              ? old.sync?.type ?? null
              : known.storage,
          }
        : null,
      backup: backupLeft(backup, hasKit(now.number)),
      sync: !sync
        ? 'off' as const
        : sync.state.type === 'synced'
          ? 'synced' as const
          : 'waiting' as const,
      isElsewhere: !!sync?.isElsewhere,
      changed: {
        done: entries.filter(({ isDone }) => isDone).length,
        all: entries.length,
      },
      left: left.value,
      trash: old?.open
        ? vaults.entries(old.number).value.filter(({ id, inTrashSince }) => inTrashSince !== null && !here.has(id)).length
        : 0,
      refused: known.refused,
      hasUnknown: known.hasUnknown || !!left.value?.hasUnknown,
      entries,
    }
  })
  // For as long as the old vault is locked
  watch(() => {
    const now = step.value
    const old = now?.type === 'fresh'
      ? oldOf(now.number)
      : null
    return now?.type === 'fresh' && old?.open
      ? { number: now.number, storage: old.sync?.type ?? null }
      : null
  }, (now) => {
    if (now && vaults.fresh(now.number).value!.storage !== now.storage)
      vaults.run(now.number, 'noteOldStorage', now.storage).catch(() => {})
  })
  const oldNumber = () => vaults.fresh(freshStep().number).value!.from
  function backUpFresh(): void {
    fromGuide(number => hasKit(number)
      ? backup.startExport(number)
      : startKit(number, isSaved => isSaved && backup.startExport(number)))
  }
  function unlockOld(): void {
    const old = oldNumber()
    leave()
    show(old)
  }
  /** On to removing the old vault, if it still has nothing that the new one lacks */
  async function removeOld(): Promise<void> {
    const now = freshStep()
    const { number } = now
    await attempt(() => lookAtLeft(number), {
      done(found) {
        freshLooks++
        left.value = found
        if (found!.entries.length || found!.others || found!.drafts || fresh.value!.refused || fresh.value!.hasUnknown)
          return
        void startRemoving(oldNumber(), number, now)
      },
      failed: code => why.value = () => vaultText(code),
    })
  }
  const showFresh = (shows: 'guide' | 'list') => set({
    ...freshStep(),
    shows,
  })
  async function tick(id: string, isDone: boolean): Promise<void> {
    await attempt(() => vaults.run(freshStep().number, 'tickFresh', [id], isDone), {
      done: () => {},
      failed: code => why.value = () => vaultText(code),
    })
  }
  async function hideFresh(): Promise<void> {
    await attempt(() => vaults.run(freshStep().number, 'endFresh'), {
      done: leave,
      failed: code => why.value = () => vaultText(code),
    })
  }

  function endCopy(): void {
    const { made } = step.value as CopyStep
    leave()
    show(made!.number)
  }

  // Vaults as a whole

  /** For the vault for passwords that the user wants after the first one: the name of the device */
  let nextDevice: string | null = null
  function createNext(): void {
    if (nextDevice !== null)
      set({ type: 'create', kind: 'passwords', device: nextDevice })
    nextDevice = null
  }

  async function create({ name, device, password, separate }: { name: string, device: string, password: string, separate: boolean }): Promise<void> {
    await attempt(() => vaults.create({
      name,
      device,
      password: toUtf8(password),
    }), {
      done(number) {
        show(number)
        nextDevice = separate
          ? device
          : null
        startKit(number, createNext, password)
      },
      failed: code => why.value = () => newVaultText(code),
    })
  }

  async function startRemoving(number: number, next: number | null = null, guide: typeof paused = null): Promise<void> {
    await attempt(() => vaults.datesOf(number), {
      done(dates) {
        set({
          type: 'remove',
          number,
          ...dates,
          next,
        })
        paused = guide
      },
      failed: code => toast(vaultText(code)),
    })
  }
  function endRemoving(): void {
    const { next } = step.value as Extract<KeysStep, { type: 'remove' }>
    leave()
    if (next !== null)
      show(next)
  }
  async function remove(): Promise<void> {
    const { number } = step.value as Extract<KeysStep, { type: 'remove' }>
    await attempt(() => vaults.removeVault(number), {
      done() {
        endRemoving()
        toast(t('vaults.nowRemoved', {
          vault: nameOf(number),
        }))
      },
      failed: code => why.value = () => vaultText(code),
    })
  }

  async function showRemoved(): Promise<void> {
    await attempt(() => vaults.removedVaults(), {
      done: vaults => set({ type: 'removed', vaults }),
      failed: code => toast(vaultText(code)),
    })
  }
  /** After a change, also one in another page. `says`: what the page says from now on, even if it stays as it was. */
  async function lookAgain(says?: () => string): Promise<RemovedVaultView[] | null> {
    const found = await vaults.removedVaults().catch(() => null)
    if (step.value?.type !== 'removed')
      return found
    if (found)
      step.value = { type: 'removed', vaults: found }
    if (says)
      why.value = says
    return found
  }
  watch(() => vaults.views.value.filter(({ removed }) => removed).map(({ number }) => number).join(), () => {
    if (step.value?.type === 'removed' && !working.value)
      void lookAgain()
  })

  /** `file`: a backup of this vault, to compare with it as soon as it is open. */
  async function putBack(number: number, file?: Blob): Promise<void> {
    const failed = (code: VaultErrorCode) => {
      if (step.value)
        void lookAgain(() => vaultText(code))
      else
        toast(vaultText(code))
    }
    await attempt(() => vaults.putBack(number), {
      done(result) {
        leave()
        backup.leave()
        if (result.type === 'inUse') {
          show(result.number)
          return backup.compareWhenOpen(result.number, result.file, 'removed')
        }
        show(number)
        toast(t('vaults.wasPutBack', {
          vault: nameOf(number),
        }))
        if (file)
          backup.compareWhenOpen(number, file, 'backup')
      },
      failed,
    })
  }

  async function deleteForGood(number: number): Promise<void> {
    const name = nameOf(number)
    await attempt(() => vaults.deleteForGood(number), {
      done() {
        toast(t('vaults.wasDeleted', { vault: name }))
        void lookAgain()
      },
      async failed(code) {
        const left = await lookAgain(() => code === 'Changed'
          ? t('vaults.putBackElsewhere')
          : vaultText(code))
        if (!left && code !== 'Changed' && step.value?.type === 'removed') {
          why.value = () => t('vaults.maybeDeleting', {
            why: vaultText(code),
            vault: name,
          })
        }
        // It began, and nobody can stop it any more.
        if (left && code !== 'Changed' && !left.some(vault => vault.number === number)) {
          why.value = undefined
          toast(t('vaults.restLater', { vault: name }))
        }
      },
      late: () => toast(t('vaults.wasDeleted', { vault: name })),
      lost: code => toast(vaultText(code)),
    })
  }

  return {
    step,
    working,
    problem,
    leave,

    /** Then on to the backup, which needs the kit. */
    startKit: (number: number) => startKit(number, isSaved => isSaved && countOf(number, false) && backup.startExport(number)),
    /** Back to the export in any case */
    startKitForExport(number: number): void {
      backup.leave()
      startKit(number, () => backup.startExport(number))
    },
    makeKit,
    confirmKit,
    toStep(type: KitStep['type']): void {
      set({ ...step.value as KitStep, type })
    },
    skipKit: () => endKit(false),
    checkOwner,
    /** For the page that asks for the password */
    endAsking(): void {
      const { next } = step.value as Extract<KeysStep, { type: 'ask' }>
      set(null)
      if (next === 'kit')
        afterKit(false)
    },
    /** Cancel, or Done after the page that says what a new kit did: that offers the export itself. */
    endKitChange(): void {
      set(null)
      afterKit(false)
    },

    startPassword,
    changePassword,
    startPasskey,
    turnOnPasskey,
    oldCopyLeft,
    changeOldCopy,
    exportNow(): void {
      const { number } = step.value as OfVault
      leave()
      backup.startExport(number)
    },

    startCopy,
    startSeparate,
    showCopied,
    /** Back to the comparison */
    cancelSeparate(): void {
      const { number, backup: opened } = step.value as CopyStep
      leave()
      void backup.compare(number, opened!.file!, 'backup')
    },
    countOf,
    makeCopy,
    copied,
    backUpCopy,
    endCopy,

    startCreating: (kind: 'first' | 'other') => {
      nextDevice = null
      leave()
      set({
        type: 'create',
        kind,
        device: deviceName(),
      })
    },
    create,
    round,
    fresh,
    startFresh,
    fromGuide,
    backUpFresh,
    unlockOld,
    removeOld,
    showFresh,
    tick,
    hideFresh,
    startRemoving,
    endRemoving,
    remove,
    showRemoved,
    putBack,
    deleteForGood,
    nameOf,
  }
}

export type Keys = ReturnType<typeof useKeys>
