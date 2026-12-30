<script setup lang="ts">
/** A box with something to know, and in the slot `actions` what can be done about it. `speak` tells of a new one. */
defineProps<{ title?: string, warning?: boolean }>()
</script>

<template>
  <div class="rounded-ctl border-2 bg-card p-3.5 wrap-anywhere" :class="warning ? 'border-warning' : 'border-transparent'">
    <p v-if="title" class="font-650" :class="warning && 'text-warning'">
      {{ title }}
    </p>
    <div class="text-muted-foreground" :class="title && 'mt-1.25'">
      <slot />
    </div>
    <div v-if="$slots.actions" class="mt-3 flex flex-wrap items-center gap-2.5">
      <slot name="actions" />
    </div>
  </div>
</template>
