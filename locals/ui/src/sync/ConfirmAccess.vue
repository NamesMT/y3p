<script setup lang="ts">
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { codeError, symbolsOf } from '../kit/code'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, SecretInput } from '../parts'

/**
 * The master password or the kit is another one now, and the user has not shown yet that they have it. The old one still
 * opens the vault on this computer, until this is answered.
 */
const { what, noKit = false, strict = false, working = false, problem, problemTitle } = defineProps<{
  vault: string
  what: 'password' | 'kit'
  /** There is no kit any more: nothing can be typed. */
  noKit?: boolean
  kitId?: string
  /** The new kit is a strict one, which opens the vault only together with the password. */
  strict?: boolean
  working?: boolean
  /** Why the last try did not work. Nothing before each new one. */
  problem?: string
  /** If it is not the wrong password or kit */
  problemTitle?: string
}>()
const emit = defineEmits<{
  /** `password`: with a strict kit */
  confirm: [typed: string, password: string | null]
  /** Read that there is no kit any more */
  seen: []
  /** Sets a new password or kit instead. The old password is enough for that. */
  another: []
  later: []
}>()

const typed = ref('')
const password = ref('')
const needsPassword = computed(() => what === 'kit' && strict)
const isMissing = ref(false)
watch([
  typed,
  password,
  () => what,
], () => isMissing.value = false)
const error = computed(() => {
  if (!isMissing.value)
    return undefined
  return what === 'kit'
    ? codeError(typed.value)
    : t('sync.typeNewPassword')
})
const form = useTemplateRef('form')
async function focusField() {
  await nextTick()
  const wrong = form.value?.querySelector<HTMLElement>('[aria-invalid=true]')
  ;(wrong ?? form.value?.querySelector('input'))?.focus()
}
watch(() => problem, problem => problem && focusField())

function confirm() {
  if (working)
    return
  isMissing.value = what === 'kit'
    ? !!codeError(typed.value) || (needsPassword.value && !password.value)
    : !typed.value
  if (isMissing.value)
    return focusField()
  emit('confirm', typed.value, needsPassword.value
    ? password.value
    : null)
}
</script>

<template>
  <Sheet v-if="what === 'kit' && noKit" :title="t('sync.noKitTitle', { vault })" :context="vault">
    <p>
      {{ t('sync.noKit') }}
    </p>
    <Problem :title="t('common.nothingChanged')" :text="problem" />
    <template #actions>
      <Button :disabled="working" @click="$emit('another')">
        {{ t('common.newKit') }}
      </Button>
      <Button kind="quiet" :loading="working" @click="$emit('seen')">
        {{ t('sync.noKitGoOn') }}
      </Button>
      <Button kind="link" :disabled="working" data-back @click="$emit('later')">
        {{ t('common.notNow') }}
      </Button>
    </template>
  </Sheet>
  <Sheet v-else :title="what === 'kit' ? t('sync.haveKitTitle') : t('sync.knowPasswordTitle')" :context="vault">
    <p v-if="what === 'kit'">
      {{ kitId ? t('sync.haveKitId', { vault, id: kitId }) : t('sync.haveKit', { vault }) }}
    </p>
    <p v-else>
      {{ t('sync.knowPassword', { vault }) }}
    </p>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="confirm">
      <Field v-if="what === 'kit'" :label="t('common.kitCode')" :hint="t('common.kitCodeHint', { number: symbolsOf(typed).length })" :error="error">
        <SecretInput v-model="typed" />
      </Field>
      <Field v-if="needsPassword" :label="t('common.masterPassword')" :hint="t('sync.strictHint')" :error="isMissing && !password ? t('common.typePassword') : undefined">
        <SecretInput v-model="password" />
      </Field>
      <Field v-if="what === 'password'" :label="t('sync.newPassword')" :error="error">
        <SecretInput v-model="typed" />
      </Field>
      <Problem :title="problemTitle || (what === 'kit' ? t('sync.notNewKit') : t('sync.notNewPassword'))" :text="problem" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ t('sync.confirm') }}
        </Button>
        <Button kind="quiet" :disabled="working" @click="$emit('another')">
          {{ what === 'kit' ? t('sync.makeOtherKit') : t('sync.setOtherPassword') }}
        </Button>
        <Button kind="link" :disabled="working" data-back @click="$emit('later')">
          {{ t('common.notNow') }}
        </Button>
      </div>
      <p class="text-small text-muted-foreground">
        {{ t('sync.notYou') }}
      </p>
    </form>
  </Sheet>
</template>
