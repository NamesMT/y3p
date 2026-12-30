<script setup lang="ts">
import { t } from '@local/locales'
import { computed } from 'vue'
import { secondsLeft, useNow } from '../lib/clock'

/** Of all codes that change every 30 seconds: they do it at the same moment, so one is enough. */
defineProps<{
  /** There are codes with another period too, which show their own time. */
  mixed?: boolean
}>()

const now = useNow()
const left = computed(() => secondsLeft(30, now.value))
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-2.5 text-small text-muted-foreground">
    <div class="h-2 min-w-18 flex flex-1 gap-0.5" aria-hidden="true">
      <span
        v-for="tick in 30"
        :key="tick"
        class="flex-1 rounded-[1px] forced-color-adjust-none"
        :class="tick > left ? 'bg-border' : left <= 5 ? 'bg-warning' : 'bg-foreground'"
      />
    </div>
    <span>{{ t(mixed ? 'entry.newCodesMixed' : 'entry.newCodes', { seconds: left }) }}</span>
  </div>
</template>
