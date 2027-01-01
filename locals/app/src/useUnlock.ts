import type { LockAfter, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { UnlockResult, Vaults } from './vault/client'
import type { FromPasskey, Typed } from './vault/protocol'
import { waits } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { computed, onScopeDispose, reactive, ref, shallowRef, watch } from 'vue'
import { askForBoth, askPasskey, hasPasskeys } from './passkey'
import { isPasswordDue } from './settings'
import { codeOf, VaultError, wipe } from './vault/protocol'
import { unlockText } from './vault/texts'

/** `null` for one that did not open it, or that the user gave up. */
export type Unlocked = 'open' | 'newPassword' | null

interface Others {
  /** Can open something else instead. */
  openCopy?: (number: number, typed: Typed, picked: LockAfter | null, signal: AbortSignal, onlyNow: boolean) => Promise<UnlockResult> | null
  /**
   * Gets once more what has just opened the vault, for the entries with the extra lock, and wipes it. Only for the password and a
   * passkey.
   */
  opened?: (number: number, given: Typed | FromPasskey) => void
}

/** The state of the lock screen, and of the page for a kit code. */
export function useUnlock(vaults: Vaults, current: Readonly<Ref<VaultView | null>>, isOnlyHere: (number: number) => void, { openCopy, opened }: Others = {}) {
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
    /** `due`: this time, only the master password does it. */
    passkey: 'unknown' as 'ready' | 'due' | 'unknown' | null,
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

  /** The question of the browser, as long as nobody has answered it */
  let question: AbortController | null = null
  let passkey: Awaited<ReturnType<Vaults['passkey']>> = null
  let looks = 0
  /** Each time that the lock screen opens: it can be another one, or none any more. */
  async function findPasskey(number: number): Promise<void> {
    const look = ++looks
    state.passkey = 'unknown'
    const found = hasPasskeys()
      ? await vaults.passkey(number).catch(() => null)
      : null
    if (look !== looks)
      return
    passkey = found
    showPasskey()
  }
  function showPasskey(): void {
    state.passkey = passkey && (isPasswordDue(passkey.typedAt, waits.password)
      ? 'due'
      : 'ready')
  }
  // Another page can change the setting meanwhile.
  watch(() => waits.password, () => {
    if (state.passkey !== 'unknown')
      showPasskey()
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
    if (now === null || open) {
      looks++
      // Another page was faster.
      question?.abort()
      return
    }
    void findPasskey(now)
    if (state.working)
      return
    // The lock screen opens.
    const { signal } = attempt
    const wait = await vaults.waitFor(now).catch(() => 0)
    if (!signal.aborted)
      countDown(wait)
  }, { immediate: true })

  async function unlock(password: string | null, code?: Uint8Array): Promise<Unlocked> {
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
    const how = code !== undefined
      ? password !== null
        ? 'strict'
        : 'normal'
      : null
    const again = opened && password !== null && code === undefined
      ? {
          password: toUtf8(password),
        }
      : undefined
    return await open(how, (to, signal) => openCopy?.(to, typed, picked.value, signal, onlyNow) ?? vaults.unlock(to, typed, state.lockAfter, signal, onlyNow), () => again)
  }

  async function open(kit: 'normal' | 'strict' | 'passkey' | null, run: (to: number, signal: AbortSignal) => Promise<UnlockResult | null>, again: () => Typed | FromPasskey | undefined): Promise<Unlocked> {
    const to = number.value!
    const unlocked = await tryOpen(to, kit, run)
    const given = again()
    if (unlocked === 'open' && given)
      opened!(to, given)
    else
      wipe(given)
    return unlocked
  }

  async function tryOpen(to: number, kit: 'normal' | 'strict' | 'passkey' | null, run: (to: number, signal: AbortSignal) => Promise<UnlockResult | null>): Promise<Unlocked> {
    const signal = nextAttempt()
    problem.value = undefined
    Object.assign(state, { working: true, wrong: false })
    try {
      const result = await run(to, signal)
      if (signal.aborted || !result)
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
        // Who used a fingerprint sees that it is locked, and has nothing to type again.
        if (signal.aborted && kit !== 'passkey')
          problem.value = () => unlockText('NotOpen', null)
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
    /** Only in the handler of a click: browsers want that. */
    withPasskey: () => {
      let again: FromPasskey | undefined
      return open('passkey', async (to, signal): Promise<UnlockResult | null> => {
        const key = passkey
        if (!key || state.passkey !== 'ready')
          return null
        // A page can stay on this screen for days. The browser needs the click without an intervening await.
        if (isPasswordDue(key.typedAt, waits.password)) {
          state.passkey = 'due'
          return null
        }
        const asking = question = new AbortController()
        const both = AbortSignal.any([signal, asking.signal])
        const secret = await (opened
          ? askForBoth(key, both)
          : askPasskey(key, both))
        if (question === asking)
          question = null
        if (both.aborted || key !== passkey || isPasswordDue(key.typedAt, waits.password)) {
          wipe(secret)
          if (!both.aborted && key === passkey)
            state.passkey = 'due'
          return null
        }
        if (secret === 'none')
          return null
        if (secret === 'cannot')
          throw new VaultError('WrongCredential')
        const given: FromPasskey = {
          passkey: secret instanceof Uint8Array
            ? secret
            : secret.key,
        }
        if (!(secret instanceof Uint8Array))
          again = { passkey: secret.lock }
        return await vaults.unlock(to, given, state.lockAfter, signal, onlyNow)
      }, () => again)
    },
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
