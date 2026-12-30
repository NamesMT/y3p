<script setup lang="ts">
import { t } from '@local/locales'
import { watch } from 'vue'
import { AlertAction, AlertDialog } from '../parts'

/** Asked before a form with unsaved changes goes away. Gives one answer each time, `keep` also for Escape. */
defineProps<{
  /** A password was generated and copied in this form. */
  copied?: boolean
}>()
const emit = defineEmits<{ answer: [answer: 'keep' | 'save' | 'discard'] }>()
const open = defineModel<boolean>('open', { required: true })

let answer: 'keep' | 'save' | 'discard' = 'keep'
watch(open, (isOpen) => {
  if (!isOpen)
    emit('answer', answer)
  answer = 'keep'
})
</script>

<template>
  <AlertDialog
    v-model:open="open"
    :title="t('form.unsavedTitle')"
    :description="copied ? t('form.copiedUnsaved') : ''"
    :cancel="t('form.keepEditing')"
  >
    <template #actions>
      <AlertAction @click="answer = 'save'">
        {{ t('common.save') }}
      </AlertAction>
      <AlertAction kind="danger" @click="answer = 'discard'">
        {{ t('form.discard') }}
      </AlertAction>
    </template>
  </AlertDialog>
</template>
