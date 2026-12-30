<script setup lang="ts">
import { t } from '@local/locales'
import { ref, watch } from 'vue'
import { Button, Dialog, Field, Input } from '../parts'
import Problem from './Problem.vue'

/** A new name for a vault or device. It stays open until the name is saved. */
const { label, name, working = false, problem } = defineProps<{
  title: string
  /** Such as "Vault name" */
  label: string
  /** The one now */
  name: string
  working?: boolean
  /** Why it was not saved. Nothing before each new try. */
  problem?: string
}>()
const emit = defineEmits<{ rename: [name: string] }>()
const open = defineModel<boolean>('open', { required: true })

const typed = ref('')
const isChecked = ref(false)
/** Since the dialog was opened: `problem` can be of an earlier time, or of something else. */
const isTried = ref(false)
watch(open, (isOpen) => {
  if (!isOpen)
    return
  typed.value = name
  isChecked.value = false
  isTried.value = false
})

function save() {
  isChecked.value = true
  if (typed.value.trim() && !working) {
    isTried.value = true
    emit('rename', typed.value.trim())
  }
}
function setOpen(isOpen: boolean) {
  if (!working)
    open.value = isOpen
}
watch(() => working, (isWorking) => {
  if (!isWorking && !problem)
    open.value = false
})
</script>

<template>
  <Dialog :open="open" :title="title" @update:open="setOpen">
    <form class="grid gap-4" novalidate @submit.prevent="save">
      <Field :label="label" :error="isChecked && !typed.trim() ? t('vault.typeName') : undefined">
        <Input v-model="typed" maxlength="100" />
      </Field>
      <Problem :title="t('vault.nameNotSaved')" :text="isTried ? problem : undefined" />
      <div class="flex flex-wrap gap-2.5">
        <Button type="submit" :loading="working">
          {{ t('common.save') }}
        </Button>
        <Button kind="quiet" :disabled="working" @click="open = false">
          {{ t('common.cancel') }}
        </Button>
      </div>
    </form>
  </Dialog>
</template>
