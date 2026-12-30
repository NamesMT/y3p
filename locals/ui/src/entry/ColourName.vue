<script setup lang="ts">
import { hueName, tileColours } from './colour'

/** The colour of an icon: a sample and its name. `null` is grey. */
defineProps<{ hue: number | null }>()
</script>

<template>
  <span class="flex items-center gap-2">
    <span class="size-5 shrink-0 rounded-full forced-color-adjust-none" :style="{ background: tileColours(hue).background }" />
    {{ hueName(hue) }}
  </span>
</template>
