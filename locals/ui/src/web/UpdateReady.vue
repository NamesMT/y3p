<script setup lang="ts">
import { t } from '@local/locales'
import { computed, watch } from 'vue'
import { speak } from '../lib/speak'
import { Button } from '../parts'

/** One quiet line above the full page. `refused`: another tab stopped the last try. */
const { refused } = defineProps<{ working?: boolean, refused?: boolean }>()
defineEmits<{ update: [] }>()

const text = computed(() => refused
  ? t('web.updateRefused')
  : t('web.updateReady'))
watch(text, speak, { immediate: true })
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-3.5 border-b px-4.5 py-2 text-small">
    <p class="min-w-0">
      {{ text }}
    </p>
    <Button kind="link" :loading="working" @click="$emit('update')">
      {{ t('web.update') }}
    </Button>
  </div>
</template>
