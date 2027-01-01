<script setup lang="ts">
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { Button, Field, SecretInput } from '../parts'
import { isCommon } from './common'
import { passwordStrength, suggestPassword } from './password'
import WeakPassword from './WeakPassword.vue'

/**
 * A form that ends with a new master password. It gives the password only when both fields agree and the user
 * insists on a weak one. Other fields stand in the slot `before`, and `check` says whether they are filled in.
 */
const { check = () => true, working = false, refused } = defineProps<{
  /** The button that sends the form */
  submit: string
  check?: () => boolean
  working?: boolean
  /** Why this password cannot be used, after the app tried. Nothing before each new try. */
  refused?: string
}>()
const emit = defineEmits<{ submit: [password: string] }>()

const form = useTemplateRef('form')
const password = ref('')
const again = ref('')
const isTooShort = ref(false)
const isDifferent = ref(false)
const isWeak = ref(false)
const isRefused = ref(false)
const shown = ref(false)
/** The last one that y3p made here */
const suggested = ref('')

watch([password, again], () => {
  isTooShort.value = false
  isDifferent.value = false
  isWeak.value = false
  isRefused.value = false
})

const strength = computed(() => passwordStrength(password.value, isCommon))

async function focus(selector: string) {
  await nextTick()
  form.value?.querySelector<HTMLElement>(selector)?.focus()
}
watch(() => refused, (text) => {
  isRefused.value = !!text
  if (text)
    focus('[data-new-password]')
}, { immediate: true })

function send(isSure = false) {
  if (working)
    return
  const isChecked = check()
  isTooShort.value = strength.value === 'refused'
  isDifferent.value = !isTooShort.value && password.value !== again.value
  if (!isChecked || isTooShort.value || isDifferent.value)
    return focus('[aria-invalid=true]')
  if (strength.value === 'weak' && !isSure) {
    isWeak.value = true
    return
  }
  if (isWeak.value) {
    isWeak.value = false
    focus('[type=submit]')
  }
  emit('submit', password.value)
}

/** The second field stays empty: who types the words once remembers them better, and has read them. */
function suggest() {
  password.value = suggested.value = suggestPassword()
  again.value = ''
  shown.value = true
  focus('[data-new-password]')
}

function change() {
  password.value = ''
  again.value = ''
  focus('[data-new-password]')
}
</script>

<template>
  <form ref="form" class="grid gap-4" novalidate @submit.prevent="send()">
    <slot name="before" />
    <div class="grid justify-items-start gap-2">
      <Field
        class="w-full"
        :label="t('common.masterPassword')"
        :hint="password && password === suggested ? t('start.suggested') : t('start.passwordHint')"
        :error="isTooShort ? t('start.tooShort') : isRefused ? refused : undefined"
      >
        <SecretInput v-model="password" v-model:shown="shown" data-new-password />
      </Field>
      <Button kind="quiet" :disabled="working" data-suggest @click="suggest">
        {{ t('start.suggest') }}
      </Button>
    </div>
    <Field :label="t('start.confirmPassword')" :error="isDifferent ? t('start.different') : undefined">
      <SecretInput v-model="again" v-model:shown="shown" />
    </Field>
    <slot />
    <WeakPassword v-if="isWeak" @change="change" @use="send(true)" />
    <div v-else class="mt-0.5 flex flex-wrap items-center gap-2.5">
      <Button type="submit" :loading="working">
        {{ submit }}
      </Button>
      <slot name="actions" />
    </div>
  </form>
</template>
