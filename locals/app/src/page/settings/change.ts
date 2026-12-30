import type { Ref } from 'vue'
import { ref } from 'vue'
import { codeOf } from '../../vault/protocol'
import { errorText } from '../../vault/texts'

/** Only what differs: another page may have changed the rest meanwhile. */
export function changesOf<T extends object>(before: T, after: T): Partial<T> {
  return Object.fromEntries(Object.entries(after).filter(([key, value]) => before[key as keyof T] !== value)) as Partial<T>
}

/** Saves a setting. `problem` says why the last one was not saved. */
export function useSaving(): { problem: Readonly<Ref<string | undefined>>, save: (run: () => Promise<unknown>) => Promise<void> } {
  const problem = ref<string>()
  return {
    problem,
    async save(run) {
      problem.value = undefined
      try {
        await run()
      }
      catch (error) {
        problem.value = errorText(codeOf(error))
      }
    },
  }
}
