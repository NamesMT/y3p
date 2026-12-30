import type { Ref } from 'vue'
import { onScopeDispose, shallowRef } from 'vue'

/** Whether the page has room for one thing at a time: less than `md:`, whose width follows the browser's text size. */
export function useNarrow(): Readonly<Ref<boolean>> {
  const wide = matchMedia('(min-width: 48rem)')
  const isNarrow = shallowRef(!wide.matches)
  const look = () => isNarrow.value = !wide.matches
  wide.addEventListener('change', look)
  onScopeDispose(() => wide.removeEventListener('change', look))
  return isNarrow
}
