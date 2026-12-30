<script setup lang="ts">
import type { LockAfter } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { Field, Select } from '../parts'
import { lockTimes } from './texts'

defineProps<{ disabled?: boolean }>()
const lockAfter = defineModel<LockAfter>({ required: true })
const time = computed({
  get: () => String(lockAfter.value) as `${LockAfter}`,
  set: (value) => {
    lockAfter.value = value === 'everyTime'
      ? value
      : Number(value) as LockAfter
  },
})
</script>

<template>
  <Field :label="t('lock.askAgain')">
    <Select v-model="time" :options="lockTimes()" :disabled="disabled" />
  </Field>
</template>
