<script setup lang="ts">
import { t } from '@local/locales'
import { ref } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Checkbox, Field, Input } from '../parts'
import NewPassword from './NewPassword.vue'

const { kind = 'first', name: startName = '', device: startDevice = '' } = defineProps<{
  /** `passwords` is the separate vault that was wanted with the first one. */
  kind?: 'first' | 'passwords' | 'other'
  /** What the fields hold at first */
  name?: string
  device?: string
  working?: boolean
  /** Why it could not be created. What was typed stays. */
  problem?: string
}>()
const emit = defineEmits<{
  /** `separate`: a vault for passwords comes after this one. */
  create: [vault: { name: string, device: string, password: string, separate: boolean }]
  back: []
}>()

const name = ref(startName)
const device = ref(startDevice)
const separate = ref(false)
const isChecked = ref(false)

function check() {
  isChecked.value = true
  return !!name.value.trim() && !!device.value.trim()
}

function create(password: string) {
  emit('create', {
    name: name.value.trim(),
    device: device.value.trim(),
    password,
    separate: separate.value,
  })
}
</script>

<!-- The core takes 1,024 bytes for a name. -->
<template>
  <Sheet :title="t('start.title', { kind })" :context="t('start.step', { number: 1 })">
    <p v-if="kind === 'passwords'">
      {{ t('start.otherPassword') }}
    </p>
    <NewPassword :submit="t('start.createVault')" :check="check" :working="working" @submit="create">
      <template #before>
        <div class="flex flex-wrap gap-2.5">
          <Field :label="t('start.vaultName')" class="min-w-45 flex-1" :error="isChecked && !name.trim() ? t('start.needsName') : undefined">
            <Input v-model="name" maxlength="100" />
          </Field>
          <Field :label="t('common.deviceName')" class="min-w-45 flex-1" :error="isChecked && !device.trim() ? t('common.giveDeviceName') : undefined">
            <Input v-model="device" maxlength="100" />
          </Field>
        </div>
      </template>
      <Checkbox
        v-if="kind === 'first'"
        v-model="separate"
        :label="t('start.separate')"
        :hint="t('start.separateHint')"
      />
      <Problem :title="t('start.notCreated')" :text="problem" />
      <template #actions>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('back')">
          {{ t('common.back') }}
        </Button>
      </template>
    </NewPassword>
  </Sheet>
</template>
