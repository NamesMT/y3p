<script setup lang="ts">
import type { Problem } from '../model'
import { t } from '@local/locales'
import { ref, watch } from 'vue'
import { AlertDialog, Button, Checkbox, Notice } from '../parts'

/** Asks before something is erased for good. It stays open until the app closes it: erasing can fail. */
defineProps<{
  title: string
  description: string
  cancel: string
  action: string
  erasing?: boolean
  problem?: Problem | null
}>()
defineEmits<{ erase: [alsoCopies: boolean] }>()
const open = defineModel<boolean>('open', { required: true })

const alsoCopies = ref(false)
watch(open, () => {
  alsoCopies.value = false
})
</script>

<template>
  <AlertDialog v-model:open="open" :title="title" :description="description" :cancel="cancel">
    <slot />
    <Checkbox v-model="alsoCopies" :label="t('trash.alsoCopies')" :hint="t('trash.alsoCopiesHint')" />
    <Notice v-if="problem" warning :title="t('trash.notErased')">
      {{ problem.text }}
    </Notice>
    <template #actions>
      <Button kind="danger" :loading="erasing" @click="$emit('erase', alsoCopies)">
        {{ action }}
      </Button>
    </template>
  </AlertDialog>
</template>
