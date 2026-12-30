<script setup lang="ts">
import { t } from '@local/locales'
import { computed } from 'vue'

const { drawing } = defineProps<{ drawing: { size: number, dark: Uint8Array } }>()

/** The light edge that readers need, in squares */
const EDGE = 4

const side = computed(() => drawing.size + 2 * EDGE)

/** One rectangle for each run of dark squares in a row. */
const path = computed(() => {
  const { size, dark } = drawing
  let path = ''
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const start = x
      while (x < size && dark[y * size + x])
        x++
      if (x > start)
        path += `M${start + EDGE} ${y + EDGE}h${x - start}v1h${start - x}z`
    }
  }
  return path
})
</script>

<!-- Black on white in every look, also with forced colours: many apps can't read it the other way round. -->
<template>
  <svg
    :viewBox="`0 0 ${side} ${side}`"
    role="img"
    :aria-label="t('kit.qrCode')"
    shape-rendering="crispEdges"
    class="shrink-0"
  >
    <rect :width="side" :height="side" fill="#fff" />
    <path :d="path" fill="#000" />
  </svg>
</template>
