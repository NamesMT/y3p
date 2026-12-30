<script setup lang="ts">
import { t } from '@local/locales'
import { ref } from 'vue'
import NewPassword from '../first-run/NewPassword.vue'
import Problem from '../lib/Problem.vue'
import { Button, Checkbox, Field, Input } from '../parts'

/** Name and password of a vault that gets copies of the entries of another one, and what to do with the trash. */
const { name: startName, trash } = defineProps<{
  submit: string
  /** What the field holds at first */
  name: string
  /** How many entries are in the trash of the other one */
  trash: number
  /** What happens to them if they are not copied */
  trashHint: string
  isOldPassword?: boolean
  working?: boolean
  problem?: string
}>()
const emit = defineEmits<{
  create: [vault: { name: string, password: string, withTrash: boolean }]
  cancel: []
}>()

const name = ref(startName)
const withTrash = ref(false)
const isChecked = ref(false)

function check() {
  isChecked.value = true
  return !!name.value.trim()
}

function create(password: string) {
  emit('create', {
    name: name.value.trim(),
    password,
    withTrash: withTrash.value,
  })
}
</script>

<template>
  <NewPassword
    :submit="submit"
    :check="check"
    :working="working"
    :refused="isOldPassword ? t('keys.isOldPassword') : undefined"
    @submit="create"
  >
    <template #before>
      <Field :label="t('keys.newName')" :error="isChecked && !name.trim() ? t('start.needsName') : undefined">
        <Input v-model="name" maxlength="100" />
      </Field>
    </template>
    <Checkbox v-if="trash" v-model="withTrash" :label="t('keys.withTrash', { number: trash })" :hint="trashHint" />
    <Problem :title="t('start.notCreated')" :text="problem" />
    <template #actions>
      <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </NewPassword>
</template>
