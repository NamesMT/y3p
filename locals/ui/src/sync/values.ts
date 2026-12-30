import type { S3Values } from '../model'
import { computed } from 'vue'
import { useNow } from '../lib/clock'

export function emptyS3(): S3Values {
  return {
    address: '',
    region: '',
    bucket: '',
    folder: '',
    keyId: '',
    secret: '',
    pathStyle: true,
  }
}

/** Until a code ends, as "9:30". `null` for one that does not. */
export function useTimeLeft(ends: () => number | null | undefined) {
  const now = useNow()
  const seconds = computed(() => {
    const end = ends()
    return end == null
      ? null
      : Math.max(0, Math.ceil((end - now.value) / 1000))
  })
  return {
    left: computed(() => seconds.value === null
      ? null
      : `${Math.floor(seconds.value / 60)}:${`${seconds.value % 60}`.padStart(2, '0')}`),
    isOver: computed(() => seconds.value === 0),
  }
}
