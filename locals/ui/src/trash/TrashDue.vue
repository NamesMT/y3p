<script setup lang="ts">
import { t } from '@local/locales'
import { Button } from '../parts'

/** One quiet line above the full page. The app leaves it out while the clock looks wrong. */
defineProps<{
  /** How many entries have been in the trash for 30 days. */
  number: number
}>()
defineEmits<{ review: [], later: [] }>()
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-3.5 border-b px-4.5 py-2 text-small">
    <p>{{ t('trash.reminder', { number }) }}</p>
    <Button kind="link" @click="$emit('review')">
      {{ t('trash.lookNow') }}
    </Button>
    <Button kind="link" @click="$emit('later')">
      {{ t('common.notNow') }}
    </Button>
  </div>
</template>
