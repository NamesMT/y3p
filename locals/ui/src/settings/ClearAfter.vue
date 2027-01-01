<script setup lang="ts">
import type { DeviceSettings } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { Field, Select } from '../parts'

/** How long copied secrets stay on the clipboard. */
const { isWeb = false } = defineProps<{
  hasOpenVault: boolean
  /** In the web app, only the tab itself can clear. */
  isWeb?: boolean
}>()
const model = defineModel<DeviceSettings['clearAfter']>({ required: true })

const values = ['15', '30', '60', 'never'] as const
const options = computed(() => values.map(value => ({
  value,
  label: t('settings.clearTime', { time: value }),
})))
const chosen = computed({
  get: () => String(model.value ?? 'never') as typeof values[number],
  set: time => model.value = time === 'never'
    ? null
    : Number(time) as 15 | 30 | 60,
})
const limits = computed(() => t(model.value === null
  ? 'settings.clearNever'
  : isWeb
    ? 'settings.clearLimitsWeb'
    : 'settings.clearLimits'))
</script>

<template>
  <Field :label="t('settings.clearAfter')" :hint="hasOpenVault ? limits : t('settings.hintLocked', { hint: limits })">
    <Select v-model="chosen" :options="options" :disabled="!hasOpenVault" />
  </Field>
</template>
