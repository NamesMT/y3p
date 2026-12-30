<script setup lang="ts">
import type { Look } from '../model'
import type { Theme } from '../theme'
import { t } from '@local/locales'
import { useTemplateRef, watchEffect } from 'vue'
import { RadioCard } from '../parts'
import { applyTheme, builtInThemes } from '../theme'

/** One of the looks to choose from, drawn in itself. */
const { look, mode, theme } = defineProps<{
  look: Look
  mode: 'light' | 'dark' | 'system'
  /** With other colours than its own */
  theme?: Theme
}>()

const element = useTemplateRef('element')
watchEffect(() => element.value && applyTheme(element.value, theme ?? builtInThemes[look], mode), { flush: 'post' })
</script>

<template>
  <div ref="element" class="min-w-31.5 flex-1 border-2 border-border rounded-ctl has-data-[state=checked]:border-foreground">
    <RadioCard plain :value="look" :label="t('look.name', { look })" class="p-3">
      <span class="text-code">482 913</span>
    </RadioCard>
  </div>
</template>
