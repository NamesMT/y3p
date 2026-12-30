import type { LookChoice } from '@local/ui'
import type { Ref } from 'vue'
import { applyTheme, themeOf } from '@local/ui'
import { shallowRef, watch } from 'vue'
import { localValue } from './platform'

const kept = localValue<LookChoice>('look', { look: 'calm', mode: 'system', colours: null })

const choice = shallowRef(kept.fallback)

let isKeeping = false

/** Only the last one of many quick changes, such as those of a slider. */
async function keep(): Promise<void> {
  if (isKeeping)
    return
  isKeeping = true
  let written
  try {
    while (written !== choice.value) {
      written = choice.value
      await kept.setValue(written)
    }
  }
  catch {}
  finally {
    isKeeping = false
  }
}

/** Draws the page in the look that the user chose, from now on. Before anything is drawn, or there is no look. */
export async function followLook(): Promise<void> {
  watch(choice, choice => applyTheme(document.documentElement, themeOf(choice), choice.mode), { flush: 'sync' })
  // Another page can change it. Our own changes come too, which may be older than what is chosen now.
  kept.watch((changed) => {
    if (!isKeeping)
      choice.value = changed
  })
  // In doubt, the first one: this never keeps anybody from their codes.
  choice.value = {
    ...await kept.getValue().catch(() => kept.fallback),
  }
}

/** `change` is for all pages. If it cannot be kept, it is for this one, until it closes. */
export function useLook(): { choice: Readonly<Ref<LookChoice>>, change: (changes: Partial<LookChoice>) => void } {
  return {
    choice,
    change(changes) {
      choice.value = {
        ...choice.value,
        ...changes,
      }
      void keep()
    },
  }
}
