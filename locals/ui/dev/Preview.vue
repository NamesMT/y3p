<script setup lang="ts">
import type { Theme } from '../src/index'
import { useTemplateRef, watchEffect } from 'vue'
import { applyTheme } from '../src/index'

/** Shows a theme inside a page with another one. */
const { theme, mode } = defineProps<{ theme: Theme, mode: 'light' | 'dark' }>()
const element = useTemplateRef('element')
watchEffect(() => applyTheme(element.value!, theme, mode), { flush: 'post' })
</script>

<template>
  <div ref="element" class="w-97.5 border border-input rounded-3 p-edge">
    <slot />
  </div>
</template>
