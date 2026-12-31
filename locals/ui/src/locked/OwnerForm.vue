<script setup lang="ts">
import { t } from '@local/locales'
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from 'vue'
import { codeError, symbolsOf } from '../kit/code'
import Problem from '../lib/Problem.vue'
import { Button, Field, SecretInput } from '../parts'

/** Asks for what opens the extra lock: biometrics/passkey, the master password, or the code of a normal kit. */
const { isBusy = false, onlyKit, error } = defineProps<{
  vaultName: string
  /** The button that sends what was typed */
  submit: string
  hasPasskey?: boolean
  /** The vault has a normal kit. A strict one opens nothing without the master password. */
  canUseKit?: boolean
  /** Nothing else opens it. A strict kit needs the master password too. */
  onlyKit?: 'normal' | 'strict'
  isBusy?: boolean
  /** What was given is right, and the entry is being changed: that can't be cancelled any more. */
  isFinal?: boolean
  /** Why the last try failed. Nothing before each new one. */
  error?: string
}>()
const emit = defineEmits<{ password: [password: string], kit: [code: string, password?: string], passkey: [], cancel: [] }>()

const way = ref<'password' | 'kit'>(onlyKit
  ? 'kit'
  : 'password')
const typed = ref('')
/** Beside the code of a strict kit */
const password = ref('')
const isMissing = ref(false)
/** What `error` is about */
const tried = ref<'typed' | 'passkey' | null>('typed')
watch([typed, password, way], () => isMissing.value = false)

const missing = computed(() => {
  if (!isMissing.value)
    return undefined
  return way.value === 'kit'
    ? codeError(typed.value)
    : t('common.typePassword')
})
const lacksPassword = computed(() => isMissing.value && onlyKit === 'strict' && !password.value)

const form = useTemplateRef('form')
async function focus(selector: string, selects = false) {
  await nextTick()
  const control = form.value?.querySelector<HTMLElement>(selector)
  control?.focus()
  if (selects && control instanceof HTMLInputElement)
    control.select()
}
onMounted(() => focus('button, input'))
// What is typed next replaces a wrong password, but not a long code with a mistake.
watch(() => error, error => error && tried.value === 'typed' && focus('input', way.value === 'password'))

function change() {
  way.value = way.value === 'kit'
    ? 'password'
    : 'kit'
  typed.value = ''
  tried.value = null
  focus('input')
}

function send() {
  if (isBusy)
    return
  const isWrong = way.value === 'kit'
    ? !!codeError(typed.value)
    : !typed.value
  isMissing.value = isWrong || (onlyKit === 'strict' && !password.value)
  if (isMissing.value) {
    focus(isWrong
      ? 'input'
      : '[data-second] input')
    return
  }
  tried.value = 'typed'
  if (way.value === 'kit') {
    emit('kit', typed.value, onlyKit === 'strict'
      ? password.value
      : undefined)
  }
  else {
    emit('password', typed.value)
  }
}
function usePasskey() {
  tried.value = 'passkey'
  emit('passkey')
}
</script>

<template>
  <form ref="form" class="grid gap-4" novalidate @submit.prevent="send">
    <template v-if="hasPasskey">
      <Button :disabled="isBusy" @click="usePasskey">
        {{ t('locked.passkey') }}
      </Button>
      <Problem :title="t('locked.notOpened')" :text="tried === 'passkey' ? error : undefined" />
      <p class="text-center text-small text-muted-foreground -my-1">
        {{ t('lock.orPassword') }}
      </p>
    </template>
    <div>
      <Field
        :key="way"
        :label="way === 'kit' ? t('common.kitCode') : t('locked.passwordOf', { vault: vaultName })"
        :hint="way === 'kit' ? t('common.kitCodeHint', { number: symbolsOf(typed).length }) : undefined"
        :error="missing ?? (tried === 'typed' ? error : undefined)"
      >
        <SecretInput v-model="typed" />
      </Field>
      <Button v-if="canUseKit" kind="link" class="mt-1 text-left!" :disabled="isBusy" @click="change">
        {{ way === 'kit' ? t('common.usePassword') : t('common.useKit') }}
      </Button>
    </div>
    <div v-if="onlyKit === 'strict'" data-second>
      <Field :label="t('common.masterPassword')" :error="lacksPassword ? t('common.typePassword') : undefined">
        <SecretInput v-model="password" />
      </Field>
    </div>
    <div class="flex flex-wrap gap-2.5">
      <Button type="submit" :kind="hasPasskey ? 'quiet' : 'main'" :loading="isBusy">
        {{ submit }}
      </Button>
      <!-- Also while it is busy: the browser may still ask for the passkey. -->
      <Button kind="quiet" data-back :disabled="isFinal" @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </div>
  </form>
</template>
