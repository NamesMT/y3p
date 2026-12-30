import type { LockAfter, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { UnlockResult, Vaults } from './vault/client'
import type { Typed } from './vault/protocol'
import { toUtf8 } from '@y3p/core'
import { computed, onScopeDispose, reactive, ref, shallowRef, watch } from 'vue'
import { codeOf, wipe } from './vault/protocol'
import { unlockText } from './vault/texts'

/** `null` for one that did not open it, or that the user gave up. */
export type Unlocked = 'open' | 'newPassword' | null

/** The state of the lock screen, and of the page for a kit code. `openCopy` can open something else instead. */
export function useUnlock(vaults: Vaults, current: Readonly<Ref<VaultView | null>>, isOnlyHere: (number: number) => void, openCopy?: (number: number, typed: Typed, picked: LockAfter | null, signal: AbortSignal, onlyNow: boolean) => Promise<UnlockResult> | null) {
  const number = computed(() => current.value?.number ?? null)
  /** Until the vault is unlocked, only this page knows it. */
  const picked = ref<LockAfter | null>(null)
  /** The page chose it, not the user. So it is not kept as the setting. */
  let onlyNow = false
  const lastLock = computed(() => number.value === null
    ? 0
    : vaults.lastLocked(number.value))
  /** Gives the text, in the language of the moment. */
  const problem = shallowRef<() => string>()
  const state = reactive({
    lastLock,
    working: false,
    wrong: false,
    /** In seconds, until the next try */
    wait: 0,
    /** The kit needs the password too. */
    strict: false,
    problem: computed(() => problem.value?.()),
    lockAfter: computed({
      get: () => picked.value ?? (number.value === null
        ? 30
        : vaults.settings(number.value).value.lockAfter),
      set(value) {
        picked.value = value
        onlyNow = false
      },
    }),
  })

  let timer: ReturnType<typeof setTimeout> | undefined
  function countDown(ms: number): void {
    clearTimeout(timer)
    const end = performance.now() + ms
    const tick = () => {
      const left = Math.max(0, end - performance.now())
      state.wait = Math.ceil(left / 1000)
      if (left)
        timer = setTimeout(tick, left % 1000 || 1000)
    }
    tick()
  }

  /** Only the last try may still say something. */
  let attempt = new AbortController()
  function nextAttempt(): AbortSignal {
    attempt.abort()
    attempt = new AbortController()
    return attempt.signal
  }

  /** A strict kit that was scanned, until its password is there too: nobody can type it again. */
  let scanned: Uint8Array | null = null
  function forgetKit(): void {
    wipe(scanned)
    scanned = null
  }

  // At once: a frozen page may do nothing after the handler that locks.
  watch(lastLock, forgetKit, { flush: 'sync' })
  // Chrome can keep a page for its back button.
  addEventListener('pagehide', reset)
  onScopeDispose(() => {
    removeEventListener('pagehide', reset)
    forgetKit()
  })

  function reset(): void {
    nextAttempt()
    forgetKit()
    problem.value = undefined
    Object.assign(state, {
      working: false,
      wrong: false,
      strict: false,
    })
  }

  watch([
    number,
    () => current.value?.open,
    lastLock,
  ], async ([now, open, lock], [before, wasOpen, previous]) => {
    if (now !== before) {
      picked.value = null
      reset()
      countDown(0)
    }
    else if (lock !== previous && state.working) {
      // Clear the fields at once, but let the worker finish counting this try before the next one.
      state.strict = false
      forgetKit()
      attempt.abort()
    }
    else if (!open && !state.working) {
      if (wasOpen)
        picked.value = null
      reset()
    }
    if (now === null || open || state.working)
      return
    // The lock screen opens.
    const { signal } = attempt
    const wait = await vaults.waitFor(now).catch(() => 0)
    if (!signal.aborted)
      countDown(wait)
  }, { immediate: true })

  async function unlock(password: string | null, code?: Uint8Array): Promise<Unlocked> {
    const kit = code !== undefined
      ? password !== null
        ? 'strict'
        : 'normal'
      : null
    const to = number.value!
    const signal = nextAttempt()
    problem.value = undefined
    Object.assign(state, { working: true, wrong: false })
    try {
      const typed = code === undefined
        ? {
            password: toUtf8(password!),
          }
        : {
            ...(password !== null && {
              password: toUtf8(password),
            }),
            kit: code,
          }
      const result = await (openCopy?.(to, typed, picked.value, signal, onlyNow) ?? vaults.unlock(to, typed, state.lockAfter, signal, onlyNow))
      if (signal.aborted)
        return null
      switch (result.type) {
        case 'open':
        case 'newPassword':
          forgetKit()
          return result.type
        case 'wrong':
        case 'wait':
          state.wrong = result.type === 'wrong'
          if (state.wrong && kit)
            problem.value = () => unlockText('WrongCredential', kit)
          countDown(result.wait)
      }
    }
    catch (error) {
      const code = codeOf(error)
      if (signal.aborted)
        return null
      if (code === 'OnlyHere') {
        isOnlyHere(to)
        forgetKit()
        return kit === 'normal'
          ? 'newPassword'
          : 'open'
      }
      if (code === 'InvalidValue' && kit === 'normal')
        state.strict = true
      else
        problem.value = () => unlockText(code, kit)
    }
    finally {
      if (attempt.signal === signal) {
        state.working = false
        if (!state.strict)
          forgetKit()
        if (signal.aborted)
          problem.value = () => unlockText('Locked', null)
      }
    }
    return null
  }

  return {
    state,
    /** The next unlocking gets another time than the setting says. */
    hasPicked: computed(() => picked.value !== null),
    /** Offers that a vault is asked for every time, without a change of its setting. */
    offerEveryTime() {
      state.lockAfter = 'everyTime'
      onlyNow = true
    },
    withPassword: (password: string) => unlock(password),
    /** Without a code, it is the one that was scanned. */
    withKit(code: string, password: string | null) {
      if (code || !scanned) {
        forgetKit()
        return unlock(password, toUtf8(code))
      }
      return unlock(password, scanned.slice())
    },
    withScanned(kit: Uint8Array) {
      forgetKit()
      scanned = kit.slice()
      return unlock(null, kit)
    },
    /** What a try still gives is dropped. */
    giveUp: reset,
  }
}
