<script setup lang="ts">
import type { ImportParts } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { Button, Notice } from '../parts'
import { missingParts } from './texts'

/** Shown only if a part of the export was not scanned. */
const { parts } = defineProps<{ parts?: ImportParts | null }>()
const emit = defineEmits<{ scan: [] }>()

const missing = computed(() => parts && missingParts(parts))
</script>

<template>
  <Notice v-if="missing" warning :title="missing">
    {{ t('import.missingAbout') }}
    <template #actions>
      <Button kind="quiet" @click="emit('scan')">
        {{ t('import.scanMissing') }}
      </Button>
    </template>
  </Notice>
</template>
