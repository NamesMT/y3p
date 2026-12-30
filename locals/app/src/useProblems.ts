import type { PopupProblem, StoreProblemView, VaultView } from '@local/ui'
import type { ComputedRef, Ref } from 'vue'
import type { Choice, Loss } from './store/save'
import type { VaultProblem, Vaults } from './vault/client'
import type { VaultErrorCode } from './vault/protocol'
import { vaultName } from '@local/ui'
import { computed, reactive, ref, shallowRef, watch } from 'vue'
import { watchClipboard } from './clipboard'
import { readSettings, writeSettings } from './settings'
import { databaseState } from './vault/marks'
import { codeOf } from './vault/protocol'
import { errorText } from './vault/texts'

export interface Problems {
  /** In place of everything */
  ofDevice: ComputedRef<StoreProblemView | null>
  /** The current vault does not open. `ofVault` follows, and stands in its place. */
  isStopped: ComputedRef<boolean>
  ofVault: ComputedRef<StoreProblemView | null>
  /** What `ofVault` shows, for the call that settles it */
  choice: ComputedRef<Choice | null>
  /** After `Changed` */
  reload: () => void
  /** Above the list of the current vault */
  listed: ComputedRef<PopupProblem[]>
  /** The ways on that the first two offer */
  retry: () => void
  read: () => void
  /** Makes a new database. */
  replace: () => Promise<void>
  isReplacing: Readonly<Ref<boolean>>
  /** Why that did not work */
  failure: ComputedRef<string | undefined>
  /** Those of the list. The page itself leads to the backup for `mayBeRemoved`. `dismiss` is for one that nothing can be done about. */
  act: (problem: PopupProblem) => Promise<void>
  dismiss: (problem: PopupProblem) => void
  /** This vault is open, but in this page alone. */
  isOnlyHere: (number: number) => void
}

/** What stands in the way of the vaults, for the screens. */
export function useProblems(vaults: Vaults, current: Readonly<Ref<VaultView | null>>): Problems {
  const { problems } = vaults
  const number = computed(() => current.value?.number ?? null)
  const find = <T extends VaultProblem['type']>(type: T) =>
    problems.value.find((problem): problem is Extract<VaultProblem, { type: T }> =>
      problem.type === type && (!('number' in problem) || problem.number === number.value))

  /** The vaults are in a place that Chrome may empty. */
  const mayBeRemoved = ref(false)
  watch(() => !!find('noDatabase'), async () => {
    const state = await databaseState().catch(() => null)
    mayBeRemoved.value = state?.place.type === 'bucket'
  }, { immediate: true })

  /** The user has seen that nothing can be saved. */
  const isRead = ref(false)
  // One warning for all vaults, also those that the user can switch to later.
  const lacksLast = computed(() => problems.value.some(problem => problem.type === 'lacksLast'))

  function withoutDatabase(canRead: boolean): StoreProblemView {
    const namesOf = (type: Loss['type']) => vaults.views.value
      .filter(({ number }) => problems.value.some(problem => problem.type === type && problem.number === number))
      .map(vaultName)
    return {
      state: 'noDatabase',
      canRead,
      canReplace: !!find('noDatabase')?.canReplace,
      notShown: namesOf('notShown'),
      lacksLast: namesOf('lacksLast'),
      oldAccess: namesOf('oldAccess'),
    }
  }

  const ofDevice = computed((): StoreProblemView | null => {
    const notStarted = find('notStarted')
    if (notStarted) {
      switch (notStarted.code) {
        case 'DiskFull':
          return { state: 'diskFull', canRead: false }
        case 'NewerDatabase':
          return { state: 'newerDatabase' }
        default:
          return { state: 'busy' }
      }
    }
    if (isRead.value || !vaults.isReady.value)
      return null
    const canRead = vaults.views.value.some(({ number, removed }) =>
      !removed && !problems.value.some(problem => problem.type === 'notShown' && problem.number === number))
    if (find('noDatabase'))
      return withoutDatabase(canRead)
    return find('diskFull')
      ? { state: 'diskFull', canRead, lacksLast: lacksLast.value }
      : null
  })

  const isReplacing = ref(false)
  const failed = ref<VaultErrorCode>()

  // What is saved of a vault that does not open. `null` until it is known.
  const states = shallowRef<{ number: number, view: StoreProblemView & { choice?: Choice } } | null>(null)
  const verdict = computed(() => find('verdict')?.verdict)
  const loads = ref(0)
  watch([number, verdict, loads], async ([number, verdict], [before], onCleanup) => {
    let isLate = false
    onCleanup(() => isLate = true)
    if (number !== before || !verdict)
      states.value = null
    if (number === null || !verdict)
      return
    const view = await vaults.storeProblem(number).catch(() => null)
    if (!isLate)
      states.value = { number, view: view ?? { state: 'busy' } }
  }, { immediate: true })

  const onlyHere = reactive(new Set<number>())
  watch(vaults.views, (views) => {
    for (const number of onlyHere) {
      if (!views.some(view => view.number === number && view.open))
        onlyHere.delete(number)
    }
  })
  /** The user has read about the clock. */
  const isClockRead = ref(false)
  // Kept on this device: otherwise each new popup would say it again.
  const savedLater = computed(() => find('savedLater')?.savedAt ?? null)
  /** `undefined` until it is known */
  const savedLaterRead = ref<number | null>()
  watch([number, savedLater], async ([number, savedAt], _, onCleanup) => {
    let isLate = false
    onCleanup(() => isLate = true)
    savedLaterRead.value = undefined
    if (number === null || savedAt === null)
      return
    const settings = await readSettings(number).catch(() => null)
    if (!isLate)
      savedLaterRead.value = settings?.savedLaterRead ?? null
  }, { immediate: true })
  /** Taken away while the app tries again, so that they are new when they come back */
  const hidden = reactive(new Set<PopupProblem['type']>())

  const { notCleared, forget: forgetClipboard } = watchClipboard()

  const listed = computed(() => {
    const device = current.value?.sync?.device
    const found: (PopupProblem | false)[] = [
      notCleared.value && { type: 'notCleared' },
      mayBeRemoved.value && { type: 'mayBeRemoved' },
      !!find('secondCopy') && { type: 'noSecondCopy' },
      !!find('oldCopy') && { type: 'oldPasswordOpens' },
      !!find('clock') && !isClockRead.value && { type: 'wrongClock' },
      savedLater.value !== null && savedLaterRead.value !== undefined && savedLaterRead.value !== savedLater.value && { type: 'savedLater' },
      number.value !== null && onlyHere.has(number.value) && { type: 'onlyHere' },
      !!device?.isTaken && !current.value?.readOnly && { type: 'sameName', name: device.name },
    ]
    return found.filter(problem => !!problem).filter(({ type }) => !hidden.has(type))
  })

  async function readSavedLater(): Promise<void> {
    const savedAt = savedLater.value
    if (number.value === null || savedAt === null)
      return
    savedLaterRead.value = savedAt
    // If that fails, it comes back in the next page.
    await writeSettings(number.value, settings => ({ ...settings, savedLaterRead: savedAt })).catch(() => {})
  }

  return {
    ofDevice,
    isStopped: computed(() => !!verdict.value || !!find('notShown')),
    ofVault: computed(() => {
      if (find('notShown')) {
        return find('noDatabase')
          ? withoutDatabase(false)
          : { state: 'diskFull', canRead: false }
      }
      return states.value?.number === number.value
        ? states.value!.view
        : null
    }),
    choice: computed(() => states.value?.number === number.value
      ? states.value!.view.choice ?? null
      : null),
    reload: () => void loads.value++,
    listed,

    // A new page does all that can be done.
    retry: () => location.reload(),
    read: () => void (isRead.value = true),
    isReplacing,
    failure: computed(() => failed.value && errorText(failed.value)),

    async replace() {
      failed.value = undefined
      isReplacing.value = true
      try {
        await vaults.replaceDatabase()
      }
      catch (error) {
        failed.value = codeOf(error)
      }
      isReplacing.value = false
    },

    async act({ type }) {
      if (type === 'notCleared') {
        hidden.add(type)
        await navigator.clipboard.writeText('').then(forgetClipboard).catch(() => {})
        hidden.delete(type)
        return
      }
      if (type !== 'noSecondCopy' && type !== 'oldPasswordOpens')
        return
      hidden.add(type)
      // It changes nothing, and each save begins with what the second copy lacks. If it fails, the problem stays.
      await vaults.run(number.value!, 'restore', []).catch(() => {})
      hidden.delete(type)
    },

    dismiss({ type }) {
      if (type === 'onlyHere' && number.value !== null)
        onlyHere.delete(number.value)
      else if (type === 'wrongClock')
        isClockRead.value = true
      else if (type === 'savedLater')
        void readSavedLater()
    },

    isOnlyHere: number => onlyHere.add(number),
  }
}
