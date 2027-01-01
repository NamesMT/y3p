<script setup lang="ts">
import type { LockAfter } from '../model'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { codeError, symbolsOf } from '../kit/code'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, SecretInput } from '../parts'
import AskAgain from './AskAgain.vue'

/**
 * Opens a locked vault with the code of its kit. The app sets `strict` when it knows that the kit is one, and
 * then this asks for the master password too.
 */
const { strict = false, working = false, wait = 0, problem } = defineProps<{
  /** Its name, or its number while that is not known */
  vault: string
  strict?: boolean
  working?: boolean
  /** How many seconds the next try has to wait: see `LockScreen`. */
  wait?: number
  /** Why the last try did not open it. Nothing before each new one. */
  problem?: string
}>()
const emit = defineEmits<{
  /** Without a password at first */
  open: [code: string, password: string | null]
  scan: []
  /** The strict kit was the wrong one. */
  anotherKit: []
  cancel: []
}>()

const lockAfter = defineModel<LockAfter>('lockAfter', { required: true })
const code = ref('')
const password = ref('')
const isMissing = ref(false)
watch([
  code,
  password,
  () => strict,
], () => isMissing.value = false)

const error = computed(() => {
  if (!isMissing.value)
    return undefined
  return strict
    ? t('common.typePassword')
    : codeError(code.value)
})

const form = useTemplateRef('form')
async function focusField() {
  await nextTick()
  form.value?.querySelector('input')?.focus()
}
// The field changes, and the focus would be lost with the old one.
watch(() => strict, () => {
  password.value = ''
  focusField()
})
watch(() => problem, problem => problem && focusField())

function open() {
  if (working || wait)
    return
  isMissing.value = strict
    ? !password.value
    : !!codeError(code.value)
  if (isMissing.value)
    return focusField()
  emit('open', code.value, strict
    ? password.value
    : null)
}
</script>

<template>
  <Sheet :title="t('lock.recover')" :context="vault">
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="open">
      <template v-if="strict">
        <p>{{ t('lock.strict') }}</p>
        <Field :label="t('common.masterPassword')" :error="error">
          <SecretInput v-model="password" />
        </Field>
        <Button kind="link" class="justify-self-start -my-1.5" :disabled="working" @click="$emit('anotherKit')">
          {{ t('common.anotherKit') }}
        </Button>
      </template>
      <template v-else>
        <p>{{ t('lock.typeCode') }}</p>
        <Field :label="t('common.kitCode')" :hint="t('common.kitCodeHint', { number: symbolsOf(code).length })" :error="error">
          <SecretInput v-model="code" />
        </Field>
        <Button kind="link" class="justify-self-start -my-1.5" :disabled="working" @click="$emit('scan')">
          {{ t('common.scanKit') }}
        </Button>
      </template>
      <AskAgain v-model="lockAfter" :disabled="working" />
      <Problem :title="t('lock.notOpened')" :text="problem" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :kind="wait ? 'quiet' : 'main'" :loading="working" v-bind="(wait || working) && { 'aria-disabled': true }">
          {{ wait ? t('lock.wait', { number: wait }) : t('lock.openVault') }}
        </Button>
        <Button kind="quiet" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
