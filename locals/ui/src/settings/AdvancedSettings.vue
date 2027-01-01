<script setup lang="ts">
import type { DeviceSettings } from '../model'
import { t } from '@local/locales'
import { computed, reactive } from 'vue'
import { Field, Select } from '../parts'
import ClearAfter from './ClearAfter.vue'

/** What most people never change. Each change is saved at once, as in `FillingSettings`. */
const { hasOpenVault } = defineProps<{
  /** Without one, nobody can change these: each of them can make y3p less careful. */
  hasOpenVault: boolean
  /** Whether this app fills in websites. Only then do websites ask for passkeys, and otherwise no other page has `clearAfter`. */
  fills: boolean
  /** Whether a passkey can unlock a vault here */
  hasPasskeys: boolean
}>()
const settings = defineModel<DeviceSettings>('settings', { required: true })

function change(changes: Partial<DeviceSettings>) {
  settings.value = {
    ...settings.value,
    ...changes,
  }
}
/** `Select` knows only texts. */
function choices<T extends number | null>(get: () => T, set: (value: T) => void, values: readonly T[], label: (value: string) => string) {
  return reactive({
    options: computed(() => values.map(value => ({
      value: String(value),
      label: label(String(value)),
    }))),
    chosen: computed({
      get: () => String(get()),
      set: text => set(values.find(value => String(value) === text)!),
    }),
  })
}
const delay = choices(() => settings.value.buttonDelay, buttonDelay => change({ buttonDelay }), [0, 250, 500, 1000, 2000], time => t('settings.buttonDelayTime', { time }))
const hiding = choices(() => settings.value.hideAfter, hideAfter => change({ hideAfter }), [10, 30, 60, 120], time => t('settings.hideTime', { time }))
const reminder = choices(() => settings.value.passwordReminder, passwordReminder => change({ passwordReminder }), [1, 7, 30, 90, null], days => t('settings.passwordReminderTime', { days }))

function hintOf(hint: string) {
  return hasOpenVault
    ? hint
    : t('settings.hintLocked', { hint })
}
</script>

<template>
  <Field v-if="fills" :label="t('settings.buttonDelay')" :hint="hintOf(t(settings.buttonDelay ? 'settings.buttonDelayHint' : 'settings.buttonDelayNone'))">
    <Select v-model="delay.chosen" :options="delay.options" :disabled="!hasOpenVault" />
  </Field>
  <ClearAfter v-else is-web :model-value="settings.clearAfter" :has-open-vault="hasOpenVault" @update:model-value="clearAfter => change({ clearAfter })" />
  <Field :label="t('settings.hideAfter')" :hint="hintOf(t('settings.hideAfterHint'))">
    <Select v-model="hiding.chosen" :options="hiding.options" :disabled="!hasOpenVault" />
  </Field>
  <Field v-if="hasPasskeys" :label="t('settings.passwordReminder')" :hint="hintOf(t(settings.passwordReminder === null ? 'settings.passwordReminderNever' : 'settings.passwordReminderHint'))">
    <Select v-model="reminder.chosen" :options="reminder.options" :disabled="!hasOpenVault" />
  </Field>
</template>
