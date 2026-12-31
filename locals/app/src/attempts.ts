import type { Ref } from 'vue'
import type { VaultErrorCode } from './vault/protocol'
import { shallowRef } from 'vue'
import { codeOf } from './vault/protocol'

/** How many tries of this page have not ended, also those whose page is gone. */
export const running = shallowRef(0)

interface Attempts {
  /**
   * Calls `run` at once: Chrome wants that for a file picker. `late` and `lost` are for a page that is gone. If the user
   * did not give the key for the extra lock, none is called.
   */
  attempt: <T>(run: () => Promise<T>, then: {
    done: (result: T) => void
    failed: (code: VaultErrorCode) => void
    late?: (result: T) => void
    lost?: (code: VaultErrorCode) => void
  }) => Promise<void>
  /** The page is gone. What a try still gives is only for `late` and `lost`. */
  giveUp: () => void
}

/** The tries of pages that follow each other, one at a time. `begin` forgets why the last one failed. */
export function attempts(working: Ref<boolean>, begin: () => void): Attempts {
  let turn = 0
  return {
    async attempt(run, then) {
      const mine = ++turn
      working.value = true
      begin()
      running.value++
      let go: () => void
      try {
        const result = await run()
        go = () => mine === turn
          ? then.done(result)
          : then.late?.(result)
      }
      catch (error) {
        const code = codeOf(error)
        go = () => code === 'GivenUp'
          ? undefined
          : mine === turn
            ? then.failed(code)
            : then.lost?.(code)
      }
      if (mine === turn)
        working.value = false
      try {
        go()
      }
      finally {
        running.value--
      }
    },

    giveUp() {
      turn++
      working.value = false
    },
  }
}
