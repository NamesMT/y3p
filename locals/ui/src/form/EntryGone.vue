<script setup lang="ts">
import { t } from '@local/locales'
import { computed } from 'vue'
import { AlertAction, AlertDialog } from '../parts'

/** The entry of a form went away while it was open. Nothing is saved yet. */
const { name, where } = defineProps<{ name: string, where: 'trash' | 'erased' }>()
defineEmits<{ restore: [], saveAsNew: [] }>()
const open = defineModel<boolean>('open', { required: true })

const title = computed(() => where === 'trash'
  ? name
    ? t('form.inTrashTitle', { name })
    : t('form.inTrashTitleUnnamed')
  : name
    ? t('form.erasedTitle', { name })
    : t('form.erasedTitleUnnamed'))
</script>

<template>
  <AlertDialog
    v-model:open="open"
    :title="title"
    :description="where === 'trash' ? t('form.inTrashAbout') : t('form.erasedAbout')"
    :cancel="t('form.keepEditing')"
  >
    <template #actions>
      <AlertAction v-if="where === 'trash'" @click="$emit('restore')">
        {{ t('form.restoreAndSave') }}
      </AlertAction>
      <AlertAction :kind="where === 'trash' ? 'quiet' : 'main'" @click="$emit('saveAsNew')">
        {{ t('form.saveAsNew') }}
      </AlertAction>
    </template>
  </AlertDialog>
</template>
