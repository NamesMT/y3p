<script setup lang="ts">
import { ChevronRight } from '@lucide/vue'

/** One of several ways to go on. A click takes it at once. */
defineProps<{ label: string, hint?: string }>()
</script>

<template>
  <button
    type="button"
    class="min-h-ctl w-full flex cursor-pointer items-center gap-3 border border-input rounded-ctl bg-card px-3.5 py-2.5 look-compact:py-1.5 text-left hover:border-foreground"
  >
    <span class="min-w-0 flex-1 wrap-anywhere">
      <span class="block font-650">{{ label }}</span>
      <span v-if="hint" class="block text-small text-muted-foreground">{{ hint }}</span>
    </span>
    <ChevronRight class="size-4 shrink-0" />
  </button>
</template>
