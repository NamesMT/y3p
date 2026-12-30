<script setup lang="ts">
import { t } from '@local/locales'
import { nextTick, ref, useTemplateRef, watch } from 'vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, SecretInput } from '../parts'

/**
 * Before what would help somebody else at an open vault: a new password or kit, another device, another storage, or
 * the end of sync for all devices.
 */
const { working, problem } = defineProps<{
  vault: string
  /** Whoever forgot the password can still copy everything to a new vault. */
  canCopy?: boolean
  working?: boolean
  /** Why the last try failed. Nothing before each new one. */
  problem?: string
}>()
const emit = defineEmits<{ check: [password: string], newVault: [], cancel: [] }>()

const password = ref('')
const isMissing = ref(false)
watch(password, () => isMissing.value = false)
const form = useTemplateRef('form')
async function focusField() {
  await nextTick()
  form.value?.querySelector('input')?.focus()
}
watch(() => problem, problem => problem && focusField())

function check() {
  if (working)
    return
  isMissing.value = !password.value
  if (isMissing.value)
    return focusField()
  emit('check', password.value)
}
</script>

<template>
  <Sheet :title="t('keys.ask')" :context="vault">
    <p>{{ t('keys.askAbout') }}</p>
    <form id="ask-password" ref="form" class="grid gap-4" novalidate @submit.prevent="check">
      <Field :label="t('common.masterPassword')" :error="isMissing ? t('common.typePassword') : problem">
        <SecretInput v-model="password" />
      </Field>
    </form>
    <template v-if="canCopy">
      <p class="text-small text-muted-foreground">
        {{ t('keys.askForgot') }}
      </p>
      <Button kind="link" class="justify-self-start -my-1.5" :disabled="working" @click="$emit('newVault')">
        {{ t('keys.copyAll') }}
      </Button>
    </template>
    <template #actions>
      <Button type="submit" form="ask-password" :loading="working">
        {{ t('common.continue') }}
      </Button>
      <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>
</template>
