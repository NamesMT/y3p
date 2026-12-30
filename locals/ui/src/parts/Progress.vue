<script setup lang="ts">
import { ProgressIndicator, ProgressRoot } from 'reka-ui'

defineProps<{
  label: string
  /** `null` while nobody knows. */
  value: number | null
  max: number
  /** One piece for each, for a few things that can be counted */
  steps?: boolean
}>()
</script>

<template>
  <ProgressRoot :model-value="value" :max="max" :aria-label="label" class="flex gap-1.5">
    <template v-if="steps">
      <span
        v-for="step in max"
        :key="step"
        class="h-1.75 flex-1 border border-input rounded-full"
        :class="step <= (value ?? 0) && 'forced-color-adjust-none border-foreground bg-foreground'"
      />
    </template>
    <span v-else class="h-1.75 flex-1 overflow-hidden border border-input rounded-full">
      <ProgressIndicator
        class="block h-full bg-foreground forced-color-adjust-none transition-[width] data-[state=indeterminate]:animate-pulse"
        :style="{ width: value === null ? '33%' : `${value / max * 100}%` }"
      />
    </span>
  </ProgressRoot>
</template>
