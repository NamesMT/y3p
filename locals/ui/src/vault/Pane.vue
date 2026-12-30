<script setup lang="ts">
import { useId } from 'vue'

/** One page beside the left column: a title, in the slot `actions` its buttons, and the content below. */
defineProps<{
  title: string
  /** It is all of the popup, so nothing else there has the main heading. */
  inPopup?: boolean
  /** On a narrow page, nothing is above it. Its title and buttons stay in sight while the rest scrolls. */
  pinned?: boolean
}>()
const id = useId()
</script>

<template>
  <section :aria-labelledby="id" class="min-h-0 flex flex-1 flex-col">
    <div
      class="flex flex-wrap items-center gap-2.5 border-b px-5 py-3.5 look-compact:(px-3.5 py-2)"
      :class="pinned && 'max-md:(px-edge pb-2 pt-[calc(8px+env(safe-area-inset-top))] bg-card [@media(min-height:30rem)]:(sticky top-0 z-10))'"
    >
      <component :is="inPopup ? 'h1' : 'h2'" :id="id" tabindex="-1" class="min-w-0 flex-1 text-[calc(var(--text)+0.25rem)] font-650 leading-tight wrap-anywhere" :class="[pinned ? 'basis-50 max-md:basis-35' : 'basis-50', !inPopup && 'max-md:(shadow-none! outline-none!)']">
        {{ title }}
      </component>
      <div v-if="$slots.actions" class="flex flex-wrap gap-2.5">
        <slot name="actions" />
      </div>
    </div>
    <div class="min-h-0 flex-1 md:overflow-y-auto">
      <div class="grid grid-cols-[minmax(0,1fr)] max-w-155 content-start gap-4 px-5 pb-7 pt-4.5 look-compact:(gap-3 px-3.5 pt-3)">
        <slot />
      </div>
    </div>
  </section>
</template>
