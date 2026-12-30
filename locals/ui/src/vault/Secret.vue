<script setup lang="ts">
import { t } from '@local/locales'
import { ref } from 'vue'
import { Button } from '../parts'
import { useHiding } from './hiding'

/** A secret that the screen has already, hidden until the user asks. */
defineProps<{ text: string, label: string }>()
const shown = ref(false)
useHiding(() => shown.value, () => {
  shown.value = false
})
</script>

<template>
  <span class="flex flex-wrap items-center gap-x-2.5">
    <span v-if="shown" class="min-w-0 whitespace-pre-wrap wrap-anywhere">{{ text }}</span>
    <span v-else aria-hidden="true">••••••••</span>
    <Button kind="link" :aria-label="t(shown ? 'entry.hideWhat' : 'entry.showWhat', { what: label })" @click="shown = !shown">
      {{ shown ? t('common.hide') : t('common.show') }}
    </Button>
  </span>
</template>
