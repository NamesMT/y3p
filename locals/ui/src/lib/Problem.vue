<script setup lang="ts">
import { watch } from 'vue'
import { Notice } from '../parts'
import { speak } from './speak'

/** What went wrong, spoken when it appears. Without a text, there is nothing. */
const { title, text, warning = true } = defineProps<{ title: string, text?: string, warning?: boolean }>()
defineSlots<{ actions?: () => unknown }>()

watch(() => text && `${title}${/[.!?。！？]$/.test(title)
  ? ''
  : '.'} ${text}`, said => said && speak(said), { immediate: true })
</script>

<template>
  <Notice v-if="text" :warning="warning" :title="title">
    {{ text }}
    <template v-if="$slots.actions" #actions>
      <slot name="actions" />
    </template>
  </Notice>
</template>
