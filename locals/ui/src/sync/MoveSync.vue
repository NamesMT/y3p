<script setup lang="ts">
import type { Key } from '@local/locales'
import type { StorageType } from '../model'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import T from '../lib/T.vue'
import { Button, Field, Input, Notice, RadioCard, RadioCards, SecretInput, Textarea } from '../parts'
import { cloudOf } from './clouds'

type What = 'other' | 'key' | 'address' | 'code' | 'give'

/** Another storage, or another way to reach the same one. */
const { storage, isMoving, startsWithCode, found, wrong } = defineProps<{
  vault: string
  storage: StorageType
  address: string
  /** It moved already, and files are still in the place before. */
  isMoving?: boolean
  startsWithCode?: boolean
  /** Where the code leads. `isSame`: only the key is new. */
  found?: { type: StorageType, address: string, isSame: boolean } | null
  working?: boolean
  /** The code does not open with this password, or the address is none. */
  wrong?: 'code' | 'address' | null
  problem?: { title: string, text: string } | null
}>()
const emit = defineEmits<{
  other: []
  /** To the update codes for the others */
  give: []
  /** In the click: Chrome asks for a new address only then. */
  key: [login: { keyId: string, secret: string }]
  address: [address: string]
  /** Looks where the code leads. */
  open: [code: string, password: string]
  follow: []
  /** What was typed or found is over. */
  back: []
  cancel: []
}>()
const cloud = computed(() => found && cloudOf(found.type))
const what = ref<What>(isMoving
  ? 'give'
  : 'other')
const step = ref<'what' | What>(startsWithCode
  ? 'code'
  : 'what')
const keyId = ref('')
const secret = ref('')
const newAddress = ref('')
const code = ref('')
const password = ref('')
const isMissing = ref(false)
watch([
  keyId,
  secret,
  newAddress,
  code,
  password,
], () => isMissing.value = false)

const form = useTemplateRef('form')
async function focusWrong() {
  await nextTick()
  form.value?.querySelector<HTMLElement>('[aria-invalid=true]')?.focus()
}
watch(() => wrong, wrong => wrong && focusWrong())

function next() {
  if (what.value === 'other')
    emit('other')
  else if (what.value === 'give')
    emit('give')
  else
    step.value = what.value
}
function back() {
  emit('back')
  step.value = 'what'
}
const typed = computed(() => {
  if (step.value === 'key')
    return [keyId.value, secret.value]
  return step.value === 'address'
    ? [newAddress.value]
    : [code.value, password.value]
})
function go() {
  isMissing.value = typed.value.some(text => !text.trim())
  if (isMissing.value)
    return focusWrong()
  if (step.value === 'key') {
    emit('key', {
      keyId: keyId.value.trim(),
      secret: secret.value.trim(),
    })
  }
  else if (step.value === 'address') {
    emit('address', newAddress.value.trim())
  }
  else {
    emit('open', code.value.trim(), password.value.trim())
  }
}
function missing(text: string, said: Extract<Key, `syncSetup.${'type' | 'paste'}${string}`>) {
  return isMissing.value && !text.trim()
    ? t(said)
    : undefined
}

const TITLES = {
  key: 'syncSetup.newKeyTitle',
  address: 'syncSetup.newAddressTitle',
  code: 'syncSetup.typeCodeTitle',
} as const
</script>

<template>
  <Sheet v-if="found" :title="t('syncSetup.followTitle')" :context="t('sync.context', { vault })">
    <p v-if="found.isSame">
      {{ t('syncSetup.foundSame', { storage: found.type, vault }) }}
    </p>
    <p v-else>
      {{ t('syncSetup.foundNew', { storage: found.type, vault, owner: cloud?.owner ?? '' }) }}
    </p>
    <p class="font-650 wrap-anywhere">
      {{ found.address }}
    </p>
    <p>
      {{ cloud ? t('syncSetup.checkAccountSignIn', { owner: cloud.owner }) : t('syncSetup.checkAddress') }}
    </p>
    <Problem :title="problem?.title ?? ''" :text="problem?.text" />
    <template #actions>
      <Button :loading="working" @click="$emit('follow')">
        {{ t('common.goOn') }}
      </Button>
      <Button kind="quiet" :disabled="working" data-back @click="$emit('back')">
        {{ t('common.back') }}
      </Button>
    </template>
  </Sheet>

  <Sheet v-else-if="step === 'what'" :title="t('sync.move')" :context="t('sync.context', { vault })">
    <p>
      <T k="syncSetup.isAt" :v="{ vault, address }">
        <template #place="{ text }">
          <span class="wrap-anywhere">{{ text }}</span>
        </template>
      </T>
    </p>
    <RadioCards v-model="what" :label="t('syncSetup.whatIsNew')" class="grid gap-2.5">
      <RadioCard v-if="!isMoving" value="other" :label="t('syncSetup.otherPlace')" :hint="t('syncSetup.otherPlaceHint')" />
      <RadioCard v-if="storage === 's3'" value="key" :label="t('syncSetup.otherKey')" :hint="t('syncSetup.otherKeyHint')" />
      <RadioCard v-else-if="storage === 'server'" value="address" :label="t('syncSetup.otherAddress')" :hint="t('syncSetup.otherAddressHint')" />
      <RadioCard value="give" :label="t('syncSetup.giveCode')" :hint="t('syncSetup.giveCodeHint')" />
      <RadioCard value="code" :label="t('syncSetup.haveCode')" :hint="t('syncSetup.haveCodeHint')" />
    </RadioCards>
    <Notice v-if="isMoving" :title="t('syncSetup.notAgainTitle')">
      {{ t('syncSetup.notAgain') }}
    </Notice>
    <template #actions>
      <Button @click="next">
        {{ t('common.continue') }}
      </Button>
      <Button kind="quiet" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>

  <Sheet v-else :key="step" :title="t(TITLES[step as keyof typeof TITLES])" :context="t('sync.context', { vault })">
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="go">
      <template v-if="step === 'key'">
        <p>
          {{ t('syncSetup.keyAbout') }}
        </p>
        <Field :label="t('syncSetup.keyId')" :error="missing(keyId, 'syncSetup.typeKeyId')">
          <Input v-model="keyId" />
        </Field>
        <Field :label="t('syncSetup.secretKey')" :error="missing(secret, 'syncSetup.typeSecretKey')">
          <SecretInput v-model="secret" />
        </Field>
      </template>
      <Field
        v-else-if="step === 'address'"
        :label="t('syncSetup.serverAddress')"
        :hint="t('syncSetup.newAddressHint')"
        :error="missing(newAddress, 'syncSetup.typeAddress') ?? (wrong === 'address' ? t('syncSetup.wrongAddress') : undefined)"
      >
        <Input v-model="newAddress" inputmode="url" placeholder="https://" />
      </Field>
      <template v-else>
        <p>
          {{ t('syncSetup.codeAbout', { vault }) }}
        </p>
        <Field :label="t('syncSetup.updateCode')" :error="missing(code, 'syncSetup.pasteUpdate')">
          <Textarea v-model="code" rows="3" placeholder="y3p-store:" />
        </Field>
        <Field
          :label="t('syncSetup.codePassword')"
          :hint="t('syncSetup.codePasswordHint')"
          :error="missing(password, 'syncSetup.typeCodePassword') ?? (wrong === 'code' ? t('syncSetup.wrongUpdate') : undefined)"
        >
          <Input v-model="password" class="font-mono" />
        </Field>
      </template>
      <Problem :title="problem?.title ?? ''" :text="problem?.text" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ step === 'code' ? t('common.continue') : t('syncSetup.change') }}
        </Button>
        <Button kind="quiet" :disabled="working" @click="startsWithCode ? $emit('cancel') : back()">
          {{ startsWithCode ? t('common.cancel') : t('common.back') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
