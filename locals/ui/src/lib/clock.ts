import type { Ref } from 'vue'
import { shallowRef } from 'vue'

const now = shallowRef(Date.now())
let runs = false

function tick() {
  now.value = Date.now()
  setTimeout(tick, 1000 - now.value % 1000)
}

/** The time in milliseconds, new at each full second: one clock for the whole page. */
export function useNow(): Readonly<Ref<number>> {
  if (!runs) {
    runs = true
    tick()
  }
  return now
}

/** How long the one-time codes with this period are still valid, in seconds. */
export function secondsLeft(period: number, now: number): number {
  return period - Math.floor(now / 1000) % period
}
