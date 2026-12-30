<script setup lang="ts">
import type { SyncView } from '../model'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import { useNow } from '../lib/clock'
import { syncText } from './texts'

/** One line under the name of a vault. If the user has to do something, it is a button that leads there. */
const { sync } = defineProps<{ sync: SyncView }>()
defineEmits<{ open: [] }>()

const now = useNow()
/** Most syncs are over before anybody could read it. */
const isLong = ref(false)
watch(() => sync.isBusy, (isBusy, _, onCleanup) => {
  isLong.value = false
  if (!isBusy)
    return
  const timer = setTimeout(() => isLong.value = true, 1000)
  onCleanup(() => clearTimeout(timer))
}, { immediate: true })

const line = computed(() => {
  const line = syncText(sync, now.value)
  return isLong.value && !line.asks
    ? {
        text: t('sync.syncing'),
        asks: false,
      }
    : line
})
</script>

<template>
  <button
    v-if="line.asks"
    type="button"
    class="block min-h-6 cursor-pointer rounded-sm text-left text-small text-warning font-650 underline-offset-3 hover:underline"
    @click="$emit('open')"
  >
    {{ line.text }}
  </button>
  <p v-else class="text-small text-muted-foreground">
    {{ line.text }}
  </p>
</template>
