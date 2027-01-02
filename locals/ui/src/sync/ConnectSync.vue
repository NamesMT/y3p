<script setup lang="ts">
import type { ConnectChoice, S3Values, StorageType, SyncFailure } from '../model'
import type { CloudType } from './clouds'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, Input, Notice, RadioCard, RadioCards, SecretInput } from '../parts'
import { cloudOf, CLOUDS } from './clouds'
import S3Fields from './S3Fields.vue'
import { failureText } from './texts'
import { emptyS3 } from './values'

/**
 * Connects a vault that is only on this computer. `connect` comes in the click, because Chrome asks for the access
 * to the address only then.
 */
const { sameServer = [], clouds = [], problem, from } = defineProps<{
  vault: string
  /** There, the browser does not ask for access. */
  isWebsite?: boolean
  /** Open vaults that are on a server already */
  sameServer?: { number: number, name: string, address: string }[]
  /** What this build can use of them */
  clouds?: CloudType[]
  /** There is no saved kit with a backup. */
  notBackedUp?: boolean
  working?: boolean
  /** Of the last try. `null` before each new one. `denied`: the user did not allow Chrome to reach the address. */
  problem?: SyncFailure | 'denied' | 'failed' | 'same' | { title: string, text: string } | { wrong: 'server' | keyof S3Values } | null
  /** Where the vault is now, if it moves away from there */
  from?: string | null
  /** It is there, was read back, and is the same. */
  isDone?: boolean
}>()
const emit = defineEmits<{ connect: [choice: ConnectChoice], addDevice: [], done: [], cancel: [] }>()

const like = computed(() => sameServer[0])
const where = ref<'like' | StorageType>(like.value
  ? 'like'
  : 'server')
const cloud = computed(() => cloudOf(where.value))
/** Also what the button for Google Drive or OneDrive does */
const title = computed(() => t(from ? 'syncSetup.moveTo' : 'syncSetup.connectTo', {
  storage: where.value,
  cloud: cloud.value?.name ?? '',
}))
const step = ref<'where' | 'details'>('where')
const address = ref('')
const invite = ref('')
const settings = ref(emptyS3())
const isMissing = ref(false)
const tried = ref(where.value)
watch([address, invite, settings, where], () => isMissing.value = false)

const wrong = computed(() => typeof problem === 'object' && problem && 'wrong' in problem
  ? problem.wrong
  : null)
const failure = computed(() => {
  if (!problem || tried.value !== where.value)
    return null
  if (typeof problem === 'object') {
    return 'title' in problem
      ? problem
      : null
  }
  if (problem === 'same') {
    return {
      title: t('syncSetup.sameTitle'),
      text: t('syncSetup.same'),
    }
  }
  if (problem === 'denied' && cloud.value) {
    return {
      title: t('syncSetup.noSignInTitle'),
      text: t('syncSetup.tryAgain'),
    }
  }
  if (problem === 'denied') {
    return {
      title: t('syncSetup.deniedTitle'),
      text: t('syncSetup.denied'),
    }
  }
  if (problem === 'failed') {
    return {
      title: t('syncSetup.notConnectedTitle'),
      text: t('syncSetup.notConnected'),
    }
  }
  return failureText(problem, where.value === 'like'
    ? 'server'
    : where.value)
})

const form = useTemplateRef('form')
async function focusWrong() {
  await nextTick()
  form.value?.querySelector<HTMLElement>('[aria-invalid=true]')?.focus()
}
watch(wrong, wrong => wrong && focusWrong())

function next() {
  if (where.value === 'like')
    connect()
  else
    step.value = 'details'
}
function connect() {
  tried.value = where.value
  if (where.value === 'like')
    return emit('connect', { type: 'like', vault: like.value!.number })
  if (where.value in CLOUDS)
    return emit('connect', { type: where.value as CloudType })
  if (where.value === 's3')
    return emit('connect', { type: 's3', settings: settings.value })
  isMissing.value = !address.value.trim() || !invite.value.trim()
  if (isMissing.value)
    return focusWrong()
  emit('connect', {
    type: 'server',
    address: address.value.trim(),
    invite: invite.value.trim(),
  })
}
</script>

<template>
  <Sheet v-if="isDone" :title="t('syncSetup.connectedTitle')" :context="t('sync.context', { vault })">
    <p>
      {{ t('syncSetup.connected', { vault }) }}
    </p>
    <Notice v-if="notBackedUp" warning :title="t('syncSetup.noBackupTitle')">
      {{ t('syncSetup.noBackup') }}
    </Notice>
    <template #actions>
      <Button @click="$emit('addDevice')">
        {{ t('syncSetup.addAnother') }}
      </Button>
      <Button kind="quiet" data-back @click="$emit('done')">
        {{ t('common.done') }}
      </Button>
    </template>
  </Sheet>

  <Sheet v-else-if="step === 'where'" :title="from ? t('syncSetup.whereToMove') : t('syncSetup.syncVault')" :context="t('sync.context', { vault })">
    <p v-if="from">
      {{ t('syncSetup.moveAbout', { vault, from }) }}
    </p>
    <p v-else>
      {{ t('syncSetup.syncAbout') }}
    </p>
    <RadioCards v-model="where" :label="t('syncSetup.where')" class="grid gap-2.5">
      <RadioCard v-if="like" value="like" :label="t('syncSetup.sameServer')" :hint="t('syncSetup.sameServerHint', { address: like.address, name: like.name })" />
      <RadioCard value="server" :label="t('syncSetup.aServer')" :hint="t('syncSetup.aServerHint')" />
      <RadioCard value="s3" :label="t('sync.s3Storage')" :hint="t('syncSetup.s3Hint')" />
      <RadioCard v-for="type in clouds" :key="type" :value="type" :label="CLOUDS[type].name" :hint="t('syncSetup.cloudHint', { folder: CLOUDS[type].folder })" />
    </RadioCards>
    <Problem :title="failure?.title ?? ''" :text="failure?.text" />
    <template #actions>
      <Button :loading="working" @click="next">
        {{ where !== 'like' ? t('common.continue') : from ? t('syncSetup.moveNow') : t('syncSetup.connect') }}
      </Button>
      <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>

  <Sheet v-else-if="cloud" :title="title" :context="t('sync.context', { vault })">
    <ul class="grid list-disc gap-2 pl-5">
      <li>{{ t('syncSetup.cloudFolder', { storage: where, folder: cloud.folder }) }}</li>
      <li>{{ t('syncSetup.cloudSees', { owner: cloud.owner }) }}</li>
      <li>{{ t('syncSetup.cloudSame', { owner: cloud.owner }) }}</li>
      <li>{{ t('syncSetup.cloudNoHelp', { owner: cloud.owner }) }}</li>
    </ul>
    <Notice v-if="isWebsite" :title="t('syncSetup.webSignInTitle', { owner: cloud.owner })">
      {{ t('syncSetup.webSignIn', { storage: where, button: t('sync.signIn') }) }}
    </Notice>
    <p>
      {{ t('syncSetup.cloudWindow', { owner: cloud.owner }) }}
    </p>
    <Problem :title="failure?.title ?? ''" :text="failure?.text" />
    <template #actions>
      <Button :loading="working" @click="connect">
        {{ title }}
      </Button>
      <Button kind="quiet" :disabled="working" @click="step = 'where'">
        {{ t('common.back') }}
      </Button>
    </template>
  </Sheet>

  <Sheet v-else :title="title" :context="t('sync.context', { vault })">
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="connect">
      <template v-if="where === 's3'">
        <p>
          {{ t('syncSetup.s3About') }}
        </p>
        <S3Fields v-model="settings" :wrong="wrong === 'server' ? null : wrong" />
      </template>
      <template v-else>
        <Field
          :label="t('syncSetup.serverAddress')"
          :hint="t('syncSetup.beginsHttps')"
          :error="isMissing && !address.trim() ? t('syncSetup.typeAddress') : wrong ? t('syncSetup.wrongAddress') : undefined"
        >
          <Input v-model="address" inputmode="url" placeholder="https://" />
        </Field>
        <Field :label="t('syncSetup.invite')" :hint="t('syncSetup.inviteHint')" :error="isMissing && !invite.trim() ? t('syncSetup.typeInvite') : undefined">
          <SecretInput v-model="invite" />
        </Field>
      </template>
      <p v-if="!isWebsite" class="text-small text-muted-foreground">
        {{ t('syncSetup.chromeAsks') }}
      </p>
      <Problem :title="failure?.title ?? ''" :text="failure?.text" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" :loading="working">
          {{ from ? t('syncSetup.moveNow') : t('syncSetup.connect') }}
        </Button>
        <Button kind="quiet" :disabled="working" @click="step = 'where'">
          {{ t('common.back') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
