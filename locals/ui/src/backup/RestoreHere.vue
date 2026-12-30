<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import { t } from '@local/locales'
import { computed, ref, useTemplateRef } from 'vue'
import NewPassword from '../first-run/NewPassword.vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { dateText } from '../lib/texts'
import { Button, Field, Input, Notice } from '../parts'
import { contents } from './texts'

/** The backup is open, and this device does not have its vault yet. */
const { savedAt, counts, device: startDevice = '', working = false } = defineProps<{
  vault: string
  /** `null` if nobody knows when the file was saved */
  savedAt: number | null
  counts: Record<EntryType, number>
  /** What the field holds at first */
  device?: string
  /** It was opened with a normal kit, so the user may not know the password. */
  needsPassword: boolean
  working?: boolean
  problem?: string
}>()
const emit = defineEmits<{
  /** `password` only if a new one was needed */
  restore: [choice: { device: string, password: string | null }]
  cancel: []
}>()

const about = computed(() => {
  const has = contents(counts)
  if (savedAt === null) {
    return has
      ? t('backup.restoreAboutUndated', { contents: has })
      : t('backup.restoreAboutEmptyUndated')
  }
  const date = dateText(savedAt)
  return has
    ? t('backup.restoreAbout', { date, contents: has })
    : t('backup.restoreAboutEmpty', { date })
})

const device = ref(startDevice)
const isChecked = ref(false)
const error = computed(() => isChecked.value && !device.value.trim()
  ? t('common.giveDeviceName')
  : undefined)

function check() {
  isChecked.value = true
  return !error.value
}

function restore(password: string | null) {
  emit('restore', {
    device: device.value.trim(),
    password,
  })
}

const form = useTemplateRef('form')
function send() {
  if (working)
    return
  if (check())
    restore(null)
  else
    form.value?.querySelector('input')?.focus()
}
</script>

<template>
  <Sheet :title="t('backup.restoreTitle', { vault })" :context="t('start.restore')">
    <p>
      {{ about }}
    </p>
    <NewPassword v-if="needsPassword" :submit="t('backup.restoreVault')" :check="check" :working="working" @submit="restore">
      <template #before>
        <Field :label="t('backup.deviceName')" :error="error">
          <Input v-model="device" maxlength="100" />
        </Field>
        <Notice :title="t('keys.set')">
          {{ t('backup.newPasswordAbout') }}
        </Notice>
      </template>
      <Problem :title="t('backup.notRestored')" :text="problem" />
      <template #actions>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </template>
    </NewPassword>
    <form v-else ref="form" class="grid gap-4" novalidate @submit.prevent="send">
      <Field :label="t('backup.deviceName')" :error="error" :hint="t('backup.samePassword')">
        <Input v-model="device" maxlength="100" />
      </Field>
      <Problem :title="t('backup.notRestored')" :text="problem" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ t('backup.restoreVault') }}
        </Button>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
