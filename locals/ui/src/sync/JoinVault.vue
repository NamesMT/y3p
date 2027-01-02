<script setup lang="ts">
import type { JoinChoice, S3Values, StorageType } from '../model'
import type { CloudType } from './clouds'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { codeError, symbolsOf } from '../kit/code'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, Input, Notice, RadioCard, RadioCards, SecretInput, Textarea } from '../parts'
import { cloudOf, CLOUDS } from './clouds'
import S3Fields from './S3Fields.vue'
import { emptyS3 } from './values'

/**
 * Gets a synced vault onto this device: where it is, and then what opens it. `join` comes in the click, because Chrome
 * asks for the access to the address only then.
 */
const { found, clouds = [], strict = false, device: startDevice = '', working = false, code: pickedCode = '', wrong = null, problem } = defineProps<{
  /** What the pairing code or the settings lead to. `null` before that. */
  found: { type: StorageType, address: string } | null
  /** What this build can use of them */
  clouds?: CloudType[]
  /** There, the browser does not ask for access. */
  isWebsite?: boolean
  /** A strict kit was typed, and it needs the master password too. */
  strict?: boolean
  device?: string
  working?: boolean
  /** The text of the file that the user chose */
  code?: string
  /** Which field of the first page is wrong */
  wrong?: 'pairing' | 'address' | keyof S3Values | null
  /** Of the last try. Nothing before each new one. */
  problem?: { title: string, text: string } | null
}>()
const emit = defineEmits<{
  file: []
  open: [choice: JoinChoice]
  /** Either a password, or the code of a kit, and of a strict one both */
  join: [typed: { password: string | null, kit: string | null }, device: string]
  /** To the first page: another code or other settings */
  back: []
  cancel: []
}>()
const foundIn = computed(() => found && cloudOf(found.type))
const way = ref<'pairing' | 'kit'>('pairing')
const place = ref<StorageType>('server')
const kitHint = computed(() => t('syncSetup.withKitHint', {
  clouds: (['none', 'one'] as const)[clouds.length] ?? 'both',
  owner: clouds[0]
    ? CLOUDS[clouds[0]].owner
    : '',
}))
const cloud = computed(() => cloudOf(place.value))
const step = ref<'way' | 'place'>('way')
const code = ref('')
const pairingPassword = ref('')
const address = ref('')
const deviceCode = ref('')
const settings = ref(emptyS3())
const password = ref('')
const kit = ref('')
const device = ref(startDevice)
/** Beside a pairing code, a kit does instead of the password. */
const usesKit = ref(false)
const byKit = computed(() => way.value === 'kit' || usesKit.value)
const isMissing = ref(false)
watch(() => pickedCode, picked => picked && (code.value = picked))
watch([
  code,
  pairingPassword,
  address,
  deviceCode,
  settings,
  password,
  kit,
  device,
  step,
  usesKit,
  () => found,
  () => strict,
], () => isMissing.value = false)

const form = useTemplateRef('form')
async function focusWrong() {
  await nextTick()
  const wrong = form.value?.querySelector<HTMLElement>('[aria-invalid=true]')
  ;(wrong ?? form.value?.querySelector<HTMLElement>('input, textarea'))?.focus()
}
watch([
  () => wrong,
  () => strict,
  () => problem,
], ([wrong, strict, problem]) => (wrong || strict || problem) && focusWrong())

function errorOf(isWrong: boolean, text: string) {
  return isMissing.value && isWrong
    ? text
    : undefined
}
const addressError = computed(() => errorOf(!address.value.trim(), t('syncSetup.typeAddress')) ?? (wrong === 'address'
  ? t('syncSetup.wrongAddress')
  : undefined))

function find() {
  if (working)
    return
  if (way.value === 'pairing') {
    isMissing.value = !code.value.trim() || !pairingPassword.value.trim()
    if (!isMissing.value) {
      return emit('open', {
        type: 'pairing',
        code: code.value.trim(),
        password: pairingPassword.value.trim(),
      })
    }
  }
  else if (step.value === 'way') {
    step.value = 'place'
    return
  }
  else if (place.value in CLOUDS) {
    return emit('open', { type: place.value as CloudType })
  }
  else if (place.value === 's3') {
    return emit('open', { type: 's3', settings: settings.value })
  }
  else {
    isMissing.value = !address.value.trim() || !deviceCode.value.trim()
    if (!isMissing.value) {
      return emit('open', {
        type: 'server',
        address: address.value.trim(),
        code: deviceCode.value.trim(),
      })
    }
  }
  void focusWrong()
}
function join() {
  if (working)
    return
  const needsPassword = !byKit.value || strict
  isMissing.value = !device.value.trim() || (needsPassword && !password.value) || (byKit.value && !!codeError(kit.value))
  if (isMissing.value)
    return focusWrong()
  emit('join', {
    password: needsPassword
      ? password.value
      : null,
    kit: byKit.value
      ? kit.value
      : null,
  }, device.value.trim())
}
</script>

<template>
  <Sheet v-if="found" :title="t('syncSetup.joining')" :context="t('start.join')">
    <div class="rounded-ctl bg-card p-4 wrap-anywhere">
      <p class="text-small text-muted-foreground">
        {{ t('syncSetup.foundAt', { storage: found.type, cloud: foundIn?.name ?? '' }) }}
      </p>
      <b class="font-650">{{ found.address }}</b>
    </div>
    <p v-if="way === 'pairing'">
      {{ foundIn ? t('syncSetup.checkAccount') : t('syncSetup.checkAddress') }}
    </p>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="join">
      <Field
        v-if="byKit"
        :label="t('common.kitCode')"
        :hint="t('syncSetup.newestKit', { number: symbolsOf(kit).length })"
        :error="isMissing ? codeError(kit) : undefined"
      >
        <SecretInput v-model="kit" />
      </Field>
      <p v-if="strict">
        {{ t('lock.strict') }}
      </p>
      <Field v-if="!byKit || strict" :label="t('common.masterPassword')" :hint="byKit ? undefined : t('syncSetup.passwordHint')" :error="errorOf(!password, t('common.typePassword'))">
        <SecretInput v-model="password" />
      </Field>
      <Button v-if="way === 'pairing'" kind="link" class="justify-self-start -my-1.5" :disabled="working" @click="usesKit = !usesKit">
        {{ usesKit ? t('common.usePassword') : t('common.useKit') }}
      </Button>
      <Field :label="t('syncSetup.nameOfDevice')" :hint="t('syncSetup.nameOfDeviceHint')" :error="errorOf(!device.trim(), t('common.giveDeviceName'))">
        <Input v-model="device" maxlength="100" />
      </Field>
      <Notice v-if="foundIn && isWebsite" :title="t('syncSetup.webSignInTitle', { owner: foundIn.owner })">
        {{ t('syncSetup.webSignIn', { storage: found!.type, button: t('sync.signIn') }) }}
      </Notice>
      <p v-if="foundIn" class="text-small text-muted-foreground">
        {{ t('syncSetup.mayAskSignIn', { storage: found.type, owner: foundIn.owner }) }}
      </p>
      <p v-else-if="!isWebsite" class="text-small text-muted-foreground">
        {{ t('syncSetup.chromeAsks') }}
      </p>
      <Problem :title="problem?.title ?? ''" :text="problem?.text" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ t('syncSetup.joinNow') }}
        </Button>
        <Button kind="quiet" data-back @click="$emit('back')">
          {{ t('common.back') }}
        </Button>
      </div>
    </form>
  </Sheet>

  <Sheet v-else-if="step === 'way'" :title="t('start.join')" :context="t('syncSetup.onThisDevice')">
    <RadioCards v-model="way" :label="t('syncSetup.how')" class="grid gap-2.5">
      <RadioCard value="pairing" :label="t('syncSetup.withDevice')" :hint="t('syncSetup.withDeviceHint')" />
      <RadioCard value="kit" :label="t('syncSetup.withKit')" :hint="kitHint" />
    </RadioCards>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="find">
      <template v-if="way === 'pairing'">
        <Field :label="t('syncSetup.pairingCode')" :hint="t('syncSetup.pairingCodeHint')" :error="errorOf(!code.trim(), t('syncSetup.pasteOrFile'))">
          <Textarea v-model="code" rows="3" />
        </Field>
        <Button kind="link" class="justify-self-start -my-1.5" :disabled="working" @click="$emit('file')">
          {{ t('syncSetup.chooseFile') }}
        </Button>
        <Field :label="t('syncSetup.pairingPassword')" :hint="t('syncSetup.pairingPasswordHint')" :error="errorOf(!pairingPassword.trim(), t('syncSetup.typePairingPassword')) ?? (wrong === 'pairing' ? t('syncSetup.wrongPairing') : undefined)">
          <Input v-model="pairingPassword" class="font-mono" />
        </Field>
      </template>
      <Problem :title="problem?.title ?? ''" :text="problem?.text" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ t('common.continue') }}
        </Button>
        <Button kind="quiet" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </div>
    </form>
  </Sheet>

  <Sheet v-else :title="t('syncSetup.whereIsVault')" :context="t('start.join')">
    <RadioCards v-model="place" :label="t('syncSetup.where')" class="grid gap-2.5">
      <RadioCard value="server" :label="t('syncSetup.onServer')" :hint="t('syncSetup.onServerHint')" />
      <RadioCard value="s3" :label="t('syncSetup.inS3')" :hint="t('syncSetup.inS3Hint')" />
      <RadioCard v-for="type in clouds" :key="type" :value="type" :label="t('syncSetup.inCloud', { cloud: CLOUDS[type].name })" :hint="t('syncSetup.inCloudHint', { owner: CLOUDS[type].owner })" />
    </RadioCards>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="find">
      <template v-if="place === 'server'">
        <Field :label="t('syncSetup.serverAddress')" :hint="t('syncSetup.beginsHttps')" :error="addressError">
          <Input v-model="address" inputmode="url" placeholder="https://" />
        </Field>
        <Field :label="t('syncSetup.deviceCode')" :hint="t('syncSetup.deviceCodeHint')" :error="errorOf(!deviceCode.trim(), t('syncSetup.typeDeviceCode'))">
          <SecretInput v-model="deviceCode" />
        </Field>
      </template>
      <p v-else-if="cloud">
        {{ t('syncSetup.cloudSignsIn', { storage: place, owner: cloud.owner }) }}
      </p>
      <S3Fields v-else v-model="settings" :wrong="wrong === 'pairing' ? null : wrong" />
      <Problem :title="problem?.title ?? ''" :text="problem?.text" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ t('common.continue') }}
        </Button>
        <Button kind="quiet" :disabled="working" @click="step = 'way'">
          {{ t('common.back') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
