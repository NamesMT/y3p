<script setup lang="ts">
import type { DeviceSettings } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { Field, Select } from '../parts'
import ClearAfter from './ClearAfter.vue'

/** What most people never change. Each change is saved at once, as in `FillingSettings`. */
defineProps<{
  /** Without one, nobody can change these: each of them can make y3p less careful. */
  hasOpenVault: boolean
  /** Whether this app fills in websites. Only then do websites ask for passkeys, and otherwise no other page has `clearAfter`. */
  fills: boolean
}>()
const settings = defineModel<DeviceSettings>('settings', { required: true })

/** The texts of a `Select` are the values. */
function choices<K extends 'buttonDelay' | 'hideAfter'>(key: K, values: readonly DeviceSettings[K][]) {
  const text = key === 'buttonDelay'
    ? 'settings.buttonDelayTime'
    : 'settings.hideTime'
  return {
    options: computed(() => values.map(value => ({
      value: String(value),
      label: t(text, {
        time: String(value),
      }),
    }))),
    chosen: computed({
      get: () => String(settings.value[key]),
      set: value => settings.value = {
        ...settings.value,
        [key]: Number(value),
      },
    }),
  }
}
const { options: delays, chosen: buttonDelay } = choices('buttonDelay', [0, 250, 500, 1000, 2000])
const { options: times, chosen: hideAfter } = choices('hideAfter', [10, 30, 60, 120])

const delayHint = computed(() => t(settings.value.buttonDelay
  ? 'settings.buttonDelayHint'
  : 'settings.buttonDelayNone'))
</script>

<template>
  <Field v-if="fills" :label="t('settings.buttonDelay')" :hint="hasOpenVault ? delayHint : t('settings.hintLocked', { hint: delayHint })">
    <Select v-model="buttonDelay" :options="delays" :disabled="!hasOpenVault" />
  </Field>
  <ClearAfter v-else :model-value="settings.clearAfter" :has-open-vault="hasOpenVault" @update:model-value="clearAfter => settings = { ...settings, clearAfter }" />
  <Field :label="t('settings.hideAfter')" :hint="hasOpenVault ? t('settings.hideAfterHint') : t('settings.hintLocked', { hint: t('settings.hideAfterHint') })">
    <Select v-model="hideAfter" :options="times" :disabled="!hasOpenVault" />
  </Field>
</template>
