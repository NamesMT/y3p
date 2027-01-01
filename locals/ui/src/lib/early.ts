import type { InjectionKey, Ref } from 'vue'
import { inject } from 'vue'

/** Whether it is too early for a click: see `site-passkeys/safe.ts`. The buttons inside look disabled then. */
export const earlyKey: InjectionKey<Readonly<Ref<boolean>>> = Symbol('early')

export function useEarly(): Readonly<Ref<boolean>> | undefined {
  return inject(earlyKey, undefined)
}
