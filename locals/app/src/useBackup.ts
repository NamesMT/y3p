import type { ComparePick, CompareProblem, CopyKind, EarlierCopyView, LockAfter, OpenProblem, PlainFormat, PlainParts, SecretPlace, Shown, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { Comparison, Source } from './backup/copies'
import type { ExportResult } from './backup/export'
import type { Settled } from './backup/restore'
import type { Choice } from './store/save'
import type { Locked } from './useLocked'
import type { Problems } from './useProblems'
import type { BackupResult, UnlockResult, Vaults } from './vault/client'
import type { Typed, VaultErrorCode } from './vault/protocol'
import { t } from '@local/locales'
import { toast } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { attempts } from './attempts'
import { checkDownload, exportBackup } from './backup/export'
import { exportPlain } from './backup/plain'
import { newVaultText } from './keys/texts'
import { compareText, openProblem, plainText, restoreText, triesText } from './page/backup/texts'
import { deviceName } from './page/device'
import { onComputerLock } from './session/locking'
import { toastNamed } from './toast'
import { codeOf, VaultError, wipe } from './vault/protocol'
import { errorText } from './vault/texts'

type RestorePreview = Extract<BackupResult, { type: 'restore' }>
export type ReadOnlyPreview = Extract<BackupResult, { type: 'readOnly' }>
type OpenStep = Extract<BackupStep, { type: 'open' }>
type CompareStep = Extract<BackupStep, { type: 'compare' }>

/** `other`: what was not taken is an earlier copy now. `newest`: the last one that was not taken. */
export interface Done extends Omit<Settled, 'other'> {
  number: number
  what: 'restored' | 'copy' | 'database'
  other: string | 'newest' | null
}

/** One page about backups, in place of everything else. */
export type BackupStep
  = | { type: 'export', number: number, result: ExportResult, isSkipping: boolean }
  /** Without encryption. `parts` once the user has typed the master password. */
    | { type: 'plain', number: number, format: PlainFormat, parts: PlainParts | null, result: ExportResult }
  /** `missing`: the vault that the backup is for. `round` is new when what was typed has to go. */
  /** `earlierFrom`: the file is an earlier copy of it from this computer, saved at this time. */
    | { type: 'open', file: File | null, strict: boolean, problem: OpenProblem | null, missing?: number, earlierFrom?: number, round: number }
    | { type: 'removed', number: number, file: File }
    | { type: 'restore', preview: RestorePreview, file: File, missing?: number }
  /** `isCopying`: the page for the new vault that everything in it goes to. `kit`: what opened it, and its extra lock. */
    | { type: 'readOnly', preview: ReadOnlyPreview, isCopying: boolean, kit: 'normal' | 'strict' }
    | { type: 'copies', number: number, copies: EarlierCopyView[] }
    | { type: 'compare', number: number, source: Source, kind: CopyKind, comparison: Comparison, /** Keeps the key of the extra lock. */ owner: object }
    | { type: 'done', done: Done }

/** What goes on when a vault is open. Without a source, that is the state of its backup. */
interface Waiting {
  number: number
  source?: Blob | string
  /** What the source is, if it is no file that the user chose */
  kind?: CopyKind
}

/**
 * Backups on the full page. `isBusy`: a vault is being opened, or still needs its new password, so nothing may
 * stand in front of that.
 */
export function useBackup(vaults: Vaults, locked: Locked, current: Readonly<Ref<VaultView | null>>, problems: Problems, isBusy: Readonly<Ref<boolean>>, use: (number: number) => void) {
  const step = shallowRef<BackupStep | null>(null)
  const working = ref(false)
  /** Makes the text again when the language changes. */
  const why = shallowRef<() => string>()
  const problem = computed(() => why.value?.())
  const compareProblem = ref<CompareProblem | null>(null)
  /** The secrets on the comparison page */
  const shown = shallowRef<(SecretPlace & { value: Shown })[]>([])
  const waiting = shallowRef<Waiting | null>(null)
  /** The vault whose state of the backup is shown */
  const home = ref<number | null>(null)
  /** The user takes the second copy, and still has to open it. */
  const taking = shallowRef<Choice | null>(null)
  /** A strict kit, until its password is there too */
  let kit: Uint8Array | null = null

  const viewOf = (number: number) => vaults.views.value.find(view => view.number === number)
  const isOpen = (number: number) => !!viewOf(number)?.open
  const tell = (number: number, text: (name: string) => string) => toastNamed(vaults, number, text)

  /** Of the comparison that is open, or opens now */
  let comparing = {}

  // Steps

  const { attempt, giveUp } = attempts(working, () => {
    why.value = undefined
    compareProblem.value = null
  })

  function set(next: BackupStep | null): void {
    const before = step.value
    step.value = next
    why.value = undefined
    compareProblem.value = null
    shown.value = []
    if (!next || next.type !== 'open' || !next.strict) {
      wipe(kit)
      kit = null
    }
    if (before && 'preview' in before && !(next && 'preview' in next && next.preview === before.preview))
      before.preview.cancel()
    // The extra lock was opened for the page as a whole.
    if (before?.type === 'compare' && !(next?.type === 'compare' && next.owner === before.owner))
      locked.letGo(before.owner)
    if (before?.type === 'plain' && !(next?.type === 'plain' && next.number === before.number))
      void vaults.closeAll(before.number).catch(() => {})
  }
  function leave(): void {
    giveUp()
    locked.letGo(comparing)
    set(null)
  }

  /** The vault whose page is open */
  const shownNumber = computed(() => {
    const now = step.value
    return now && (now.type === 'export' || now.type === 'plain' || now.type === 'compare' || now.type === 'copies')
      ? now.number
      : null
  })
  // A locked vault clears its pages. At once: a frozen page may do nothing after the handler that locks.
  watch(() => shownNumber.value !== null && !isOpen(shownNumber.value), isLost => isLost && leave(), { flush: 'sync' })
  watch(() => shownNumber.value !== null && current.value?.number !== shownNumber.value, isLost => isLost && leave())
  // Chrome can keep a page for its back button.
  addEventListener('pagehide', leave)
  watch(() => current.value?.number, (number) => {
    if (taking.value?.number !== number)
      taking.value = null
    if (!step.value)
      why.value = undefined
  })

  /** For what the user typed or opened, when the computer locks */
  const stopListening = onComputerLock(() => {
    const now = step.value
    if (now?.type === 'open') {
      leave()
      set({
        ...now,
        strict: false,
        problem: null,
        round: now.round + 1,
      })
    }
  })
  onScopeDispose(() => {
    stopListening()
    removeEventListener('pagehide', leave)
    leave()
  })

  function closeWith(preview: RestorePreview | ReadOnlyPreview): void {
    preview.signal.addEventListener('abort', () => {
      const now = step.value
      if (working.value || !now || !('preview' in now) || now.preview !== preview)
        return
      leave()
      toast(t('backup.closed'))
    })
  }

  // Opening a file

  const opening = (file: File | null, missing?: number): OpenStep => ({
    type: 'open',
    file,
    strict: false,
    problem: null,
    missing,
    round: 0,
  })

  function open(missing?: number): void {
    leave()
    step.value = opening(null, missing)
  }

  /** The newest earlier copy of a missing vault, if there is nothing newer of it */
  async function openEarlier(missing: number): Promise<void> {
    await attempt(() => vaults.earlierCopy(missing), {
      done(found) {
        if (!found)
          return problems.reload()
        set({
          ...opening(new File([found.file], 'earlier.y3p'), missing),
          earlierFrom: found.savedAt,
        })
      },
      failed: notSettled,
    })
  }

  function arrive(result: BackupResult, file: File, missing?: number, kit: 'normal' | 'strict' = 'normal'): void {
    switch (result.type) {
      case 'kit':
        return set(opening(file, missing))
      case 'locked':
        set(null)
        waiting.value = { number: result.number, source: file }
        return use(result.number)
      case 'removed':
        return set({ type: 'removed', number: result.number, file })
      case 'compare':
        use(result.number)
        if (!result.comparison)
          return void compare(result.number, file, 'backup')
        return set({
          type: 'compare',
          number: result.number,
          source: file,
          kind: 'backup',
          comparison: result.comparison,
          owner: {},
        })
      case 'restore':
        set({
          type: 'restore',
          preview: result,
          file,
          missing,
        })
        return closeWith(result)
      case 'readOnly':
        set({
          type: 'readOnly',
          preview: result,
          isCopying: false,
          kit,
        })
        return closeWith(result)
    }
  }

  const drop = (result: BackupResult): void => void ('cancel' in result && result.cancel())

  async function choose(file: File): Promise<void> {
    const missing = step.value?.type === 'open'
      ? step.value.missing
      : undefined
    await attempt(() => vaults.openBackup(file, undefined, missing), {
      done: result => arrive(result, file, missing),
      failed: code => set({
        ...opening(file, missing),
        problem: openProblem(code, false),
      }),
      late: drop,
    })
  }

  /** `code`: typed, or as it was scanned */
  async function tryKit(code: string | Uint8Array, password?: string): Promise<void> {
    const now = step.value as OpenStep
    const file = now.file!
    const typed: Extract<Typed, { kit: Uint8Array }> = {
      kit: password !== undefined
        ? kit!.slice()
        : typeof code === 'string'
          ? toUtf8(code)
          : code,
      ...(password !== undefined && {
        password: toUtf8(password),
      }),
    }
    // The first one is wiped after the try.
    const kept = typed.kit.slice()
    step.value = { ...now, problem: null }
    await attempt(() => vaults.openBackup(file, typed, now.missing), {
      done: result => arrive(result, file, now.missing, password === undefined
        ? 'normal'
        : 'strict'),
      failed(code) {
        if (code === 'InvalidValue' && password === undefined) {
          kit = kept
          step.value = { ...now, strict: true, problem: null }
        }
        else {
          step.value = {
            ...now,
            problem: openProblem(code, true),
          }
        }
      },
      late: drop,
    })
    if (kit !== kept)
      wipe(kept)
  }

  async function restore({ device, password }: { device: string, password: string | null }): Promise<void> {
    const { preview, file, missing } = step.value as Extract<BackupStep, { type: 'restore' }>
    await attempt(() => preview.restore(device, password === null
      ? undefined
      : toUtf8(password)), {
      done({ number, hasOther, ...settled }) {
        set(null)
        use(number)
        finish({
          number,
          what: 'restored',
          ...settled,
          other: hasOther
            ? 'newest'
            : null,
        })
      },
      failed(code) {
        switch (code) {
          case 'NotOpen':
            set(opening(file, missing))
            return toast(t('backup.closed'))
          case 'NotKnown':
            leave()
            return toast(errorText(code))
          // Another page was faster: the file leads somewhere else now.
          case 'Changed':
            set(opening(null, missing))
            return void choose(file)
          default:
            why.value = () => restoreText(code)
        }
      },
      late: ({ number }) => tell(number, vault => t('backup.restored', { vault })),
      lost: code => toast(restoreText(code)),
    })
  }

  function showCopying(isCopying: boolean): void {
    set({ ...step.value as Extract<BackupStep, { type: 'readOnly' }>, isCopying })
  }
  /** Everything in a backup that can only be read. `done` shows what came of it. */
  async function copyAll({ name, password, withTrash }: { name: string, password: string, withTrash: boolean }, done: (preview: ReadOnlyPreview, made: Awaited<ReturnType<ReadOnlyPreview['copy']>>) => void): Promise<void> {
    const { preview, kit } = step.value as Extract<BackupStep, { type: 'readOnly' }>
    const say = (code: VaultErrorCode) => toast(t('keys.newNotCreated', {
      why: newVaultText(code, true),
    }))
    await attempt(() => locked.withBackup(preview, kit, null, () => preview.copy({
      name,
      device: deviceName(),
      password: toUtf8(password),
      withTrash,
    })), {
      done(made) {
        set(null)
        done(preview, made)
      },
      failed(code) {
        if (preview.signal.aborted) {
          leave()
          return code === 'NotOpen'
            ? toast(t('backup.closed'))
            : say(code)
        }
        why.value = () => newVaultText(code, true)
      },
      late: ({ number }) => tell(number, vault => t('keys.copiesInNew', { vault })),
      lost: say,
    })
  }

  // Comparing

  /** Asks for the extra lock once, and then the page has it. */
  const withLock = <T>(number: number, owner: object, run: () => Promise<T>) => locked.withAll([number], { keeps: owner }, run)

  async function sourceOf(number: number, source: Source | 'newest'): Promise<Source> {
    if (source !== 'newest')
      return source
    // In the order of the saves
    const found = (await vaults.run(number, 'earlierCopies')).findLast(({ before }) => before === 'damage')
    if (!found)
      throw new VaultError('NotFound')
    return found.id
  }

  async function compare(number: number, from: Source | 'newest', kind: CopyKind, why: CompareProblem | null = null): Promise<void> {
    const before = step.value
    const owner = comparing = before?.type === 'compare' && before.number === number
      ? before.owner
      : {}
    await attempt(async () => {
      const source = await sourceOf(number, from)
      return { source, comparison: await withLock(number, owner, () => vaults.run(number, 'compare', source)) }
    }, {
      late: () => locked.letGo(owner),
      done({ source, comparison }) {
        set({
          type: 'compare',
          number,
          source,
          kind,
          comparison,
          owner,
        })
        compareProblem.value = why
      },
      failed(code) {
        // A list that is out of date is of no use.
        if (step.value?.type === 'compare')
          set(null)
        toast(compareText(code))
      },
    })
  }
  const compareAgain = ({ number, source, kind }: CompareStep) => compare(number, source, kind, 'changed')

  async function bringBack(picks: ComparePick[]): Promise<void> {
    const now = step.value as CompareStep
    const { number, source, comparison, owner } = now
    const [only, ...more] = picks
    await attempt(() => withLock(number, owner, () => vaults.run(number, 'bringBack', source, comparison.save, picks)), {
      done(unsealed) {
        set(null)
        tell(number, vault => t('compare.savedTo', { vault }))
        locked.tell(number, more.length
          ? null
          : only!.id, unsealed)
      },
      failed(code) {
        switch (code) {
          // The new list shows what was saved.
          case 'Changed':
          case 'NotKnown':
            return void compareAgain(now)
          case 'TooLarge':
            compareProblem.value = 'tooLarge'
            break
          case 'DiskFull':
            compareProblem.value = 'diskFull'
            break
          default:
            compareProblem.value = 'failed'
        }
      },
      late: () => tell(number, vault => t('compare.savedTo', { vault })),
      lost: code => toast(errorText(code)),
    })
  }

  const isAt = (a: SecretPlace) => (b: SecretPlace) => a.id === b.id && a.key === b.key && a.side === b.side
  function hide(place: SecretPlace): void {
    const isIt = isAt(place)
    shown.value = shown.value.filter(secret => !isIt(secret))
  }
  async function reveal({ id, key, side }: SecretPlace): Promise<void> {
    const now = step.value as CompareStep
    const place = { id, key, side }
    try {
      const value = await withLock(now.number, now.owner, () => vaults.run(now.number, 'revealCopy', now.source, now.comparison.save, place))
      if (step.value !== now)
        return
      hide(place)
      shown.value = [
        ...shown.value,
        { ...place, value },
      ]
    }
    catch (error) {
      if (step.value !== now || working.value)
        return
      const code = codeOf(error)
      if (code === 'Changed')
        await compareAgain(now)
      else if (code !== 'GivenUp')
        toast(compareText(code))
    }
  }

  async function showCopies(number: number): Promise<void> {
    await attempt(() => vaults.run(number, 'earlierCopies'), {
      done: copies => set({ type: 'copies', number, copies }),
      failed(code) {
        set(null)
        toast(compareText(code))
      },
    })
  }

  // Exporting

  function startExport(number: number): void {
    leave()
    step.value = {
      type: 'export',
      number,
      result: null,
      isSkipping: false,
    }
  }

  /** Straight from the click */
  async function exportNow(): Promise<void> {
    const now = step.value as Extract<BackupStep, { type: 'export' }>
    await attempt(() => exportBackup(vaults, now.number), {
      done: result => result && set({ ...now, result }),
      failed: code => why.value = () => errorText(code),
      late: result => result?.state === 'saved' && toast(t('backup.saved')),
      lost: code => toast(code === 'RecordBackup'
        ? errorText(code)
        : t('backup.notSavedWhy', {
            why: errorText(code),
          })),
    })
  }

  /** The file that the browser has downloaded, as the user chose it again */
  async function checkExport(file: File): Promise<void> {
    const now = step.value as Extract<BackupStep, { type: 'export' }>
    const { written, file: name } = now.result as Extract<ExportResult, { state: 'handed' }>
    await attempt(() => checkDownload(vaults, now.number, written!, file), {
      done(isSame) {
        if (isSame) {
          set({
            ...now,
            result: { state: 'saved', file: file.name },
          })
        }
        else {
          why.value = () => t('backup.notSame', { file: name })
        }
      },
      failed: code => why.value = () => errorText(code),
      late: isSame => isSame && toast(t('backup.saved')),
      lost: code => toast(errorText(code)),
    })
  }

  function startPlain(number: number): void {
    leave()
    step.value = {
      type: 'plain',
      number,
      format: 'json',
      parts: null,
      result: null,
    }
  }

  async function checkPlain(password: string, format: PlainFormat): Promise<void> {
    const now = step.value as Extract<BackupStep, { type: 'plain' }>
    await attempt(async () => {
      try {
        // Also the key of the extra lock, until the file is saved or the user leaves
        const checked = await vaults.openAll(now.number, {
          password: toUtf8(password),
        }, format === 'json')
        return checked.type === 'right'
          ? await vaults.run(now.number, 'plainParts', format)
          : checked
      }
      catch (error) {
        void vaults.closeAll(now.number).catch(() => {})
        throw error
      }
    }, {
      done: (found) => {
        if ('type' in found)
          why.value = () => triesText(found)
        else
          set({ ...now, format, parts: found })
      },
      failed: code => why.value = () => errorText(code),
      late: () => void vaults.closeAll(now.number).catch(() => {}),
    })
  }

  /** Straight from the click */
  async function savePlain(): Promise<void> {
    const now = step.value as Extract<BackupStep, { type: 'plain' }>
    // It went when another vault was locked. Then the user gives the password again.
    if (!vaults.holdsAll(now.number))
      return set({ ...now, parts: null })
    await attempt(() => exportPlain(vaults, now.number, now.format), {
      done(result) {
        if (!result)
          return
        void vaults.closeAll(now.number).catch(() => {})
        set({ ...now, result })
      },
      failed: code => why.value = () => plainText(code),
      late: result => result?.state === 'saved' && toast(t('plainExport.savedLate')),
      lost: code => toast(plainText(code)),
    })
  }

  function skipExport(isSure = false): void {
    const now = step.value as Extract<BackupStep, { type: 'export' }>
    if (isSure || viewOf(now.number)?.backup.state !== 'none')
      leave()
    else
      set({ ...now, isSkipping: true })
  }

  // After damage

  /** Nothing to say if nothing was lost and there is nothing to compare. */
  function finish(done: Done): void {
    if (done.deleted || done.oldCopyLeft || done.notRemoved.length || done.other !== null)
      set({ type: 'done', done })
    else if (done.what === 'restored')
      tell(done.number, vault => t('backup.restored', { vault }))
  }

  function notSettled(code: VaultErrorCode): void {
    why.value = () => errorText(code)
    if (code === 'Changed')
      problems.reload()
  }

  function take(which: 'copy' | 'database'): void {
    const choice = problems.choice.value
    if (!choice)
      return
    why.value = undefined
    if (which === 'copy') {
      taking.value = choice
      return
    }
    void attempt(() => vaults.keepDatabase(choice), {
      done: settled => finish({ ...settled, number: choice.number, what: 'database' }),
      failed: notSettled,
      late: settled => finish({ ...settled, number: choice.number, what: 'database' }),
      lost: code => toast(errorText(code)),
    })
  }

  /** For `useUnlock`: opens the second copy, if that is what the user is doing. */
  function openCopy(number: number, typed: Typed, lockAfter: LockAfter | null, signal: AbortSignal, onlyNow: boolean): Promise<UnlockResult> | null {
    const choice = taking.value
    if (choice?.number !== number)
      return null
    const again = (): void => {
      taking.value = null
      notSettled('Changed')
    }
    return vaults.takeSecondCopy(choice, typed, signal, lockAfter ?? undefined, onlyNow).then((result) => {
      if (result.type === 'problem')
        again()
      const { deleted, other, oldCopyLeft, notRemoved } = result
      if (deleted !== undefined && other !== undefined && oldCopyLeft !== undefined && notRemoved) {
        finish({
          deleted,
          other,
          oldCopyLeft,
          notRemoved,
          number,
          what: 'copy',
        })
      }
      // It was saved, but it did not stay open.
      if (result.type === 'locked')
        throw new VaultError('NotOpen')
      if (result.onlyHere)
        problems.isOnlyHere(number)
      return result
    }, (error) => {
      if (codeOf(error) === 'Changed')
        again()
      throw error
    })
  }
  watch(problems.isStopped, isStopped => !isStopped && (taking.value = null))

  function forget(number: number): void {
    void attempt(() => vaults.forget(number), {
      done: () => {},
      failed: notSettled,
      lost: code => toast(errorText(code)),
    })
  }

  // Waiting for a vault to open

  function goOn(): void {
    const { number, source, kind } = waiting.value!
    waiting.value = null
    if (source === undefined)
      home.value = number
    else if (source instanceof File && !kind)
      void choose(source)
    else
      void compare(number, source, kind ?? 'other')
  }
  watch(() => {
    const number = waiting.value?.number
    return number !== undefined && current.value?.number === number && current.value.open
      && !isBusy.value && !step.value && !working.value
  }, isReady => isReady && goOn())

  return {
    step,
    working,
    problem,
    compareProblem,
    shown,
    waiting,
    taking,
    isHome: computed(() => !!current.value?.open && home.value === current.value.number),

    /** The state of the backup of the current vault */
    showHome(): void {
      const { number, open } = current.value!
      if (open)
        home.value = number
      else
        waiting.value = { number }
    },
    leaveHome: () => void (home.value = null),
    leave,

    open,
    openEarlier,
    choose,
    tryKit: (code: string | Uint8Array) => tryKit(code),
    tryPassword: (password: string) => tryKit('', password),
    anotherKit(): void {
      const now = step.value as OpenStep
      set({ ...now, strict: false, problem: null })
    },
    restore,
    showCopying,
    copyAll,

    compare,
    compareOther({ number, other }: Done): void {
      set(null)
      waiting.value = { number, source: other! }
    },
    /** As soon as the vault is open */
    compareWhenOpen(number: number, source: Blob, kind: CopyKind): void {
      waiting.value = { number, source, kind }
      use(number)
    },
    bringBack,
    reveal,
    hide,
    showCopies,

    startExport,
    exportNow,
    checkExport,
    startPlain,
    checkPlain,
    savePlain,
    skipExport,

    take,
    openCopy,
    forget,
  }
}

export type Backup = ReturnType<typeof useBackup>
