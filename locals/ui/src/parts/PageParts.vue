<script setup lang="ts">
import { TooltipProvider } from 'reka-ui'
import { defineAsyncComponent, ref, watch } from 'vue'
import { spoken } from '../lib/speak'
import { current } from './toast'

/** Around everything on a page, once: it has what the tooltips need, the toasts, and what is spoken. */
defineProps<{
  /** Toasts stand above the tabs at the bottom, not in the corner. In a dialog, they are at its top. */
  popup?: boolean
}>()

// Loaded with the first toast. Most popups close without one.
const Toasts = defineAsyncComponent(() => import('./Toasts.vue'))
const hasToasts = ref(!!current.value)
watch(current, () => {
  hasToasts.value = true
}, { once: true })
</script>

<!-- The element that speaks is always there, or a screen reader would miss its first text. -->
<template>
  <TooltipProvider :delay-duration="300">
    <slot />
  </TooltipProvider>
  <Toasts v-if="hasToasts" :popup="popup" />
  <div aria-live="polite" class="sr-only">
    <p v-for="{ id, text } in spoken" :key="id">
      {{ text }}
    </p>
  </div>
</template>
