<script setup lang="ts">
import { t } from '@local/locales'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'

/** For a vault that was never exported. */
defineProps<{ vault: string }>()
defineEmits<{ back: [], skip: [] }>()
</script>

<template>
  <Sheet :title="t('backup.skipTitle')" :context="t('backup.context', { vault })">
    <Notice warning :title="t('backup.skipWarning')">
      {{ t('backup.skipAbout', { vault }) }}
      <template #actions>
        <Button kind="quiet" data-back @click="$emit('back')">
          {{ t('backup.skipBack') }}
        </Button>
        <Button kind="link" @click="$emit('skip')">
          {{ t('backup.skipAnyway') }}
        </Button>
      </template>
    </Notice>
    <p>{{ t('backup.skipLater', { vault }) }}</p>
  </Sheet>
</template>
