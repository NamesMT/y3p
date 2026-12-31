<script setup lang="ts">
import type { PasskeyOffer } from '../model'
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import { entryName } from '../entry/texts'
import Problem from '../lib/Problem.vue'
import { isolated } from '../lib/texts'
import { Button, Checkbox, Field, Input, Select } from '../parts'
import { optionOf } from '../vault/texts'
import SiteWindow from './SiteWindow.vue'
import { websiteParts } from './website'

const { website, offers } = defineProps<{
  website: PasskeyWebsite
  topWebsite?: PasskeyWebsite | null
  userName: string
  earlier?: boolean
  /** First choice first. */
  offers: readonly PasskeyOffer[]
  working?: boolean
  problem?: string
}>()
defineEmits<{
  create: [choice: { vault: number, name: string, locks: boolean, verify?: boolean }]
  browser: []
  cancel: []
}>()

const choices = computed(() => offers.map(({ vault }) => optionOf(vault)))
const vault = ref(choices.value.find(option => !option.disabled)?.value)
const selected = computed(() => offers.find(offer => offer.vault.number === Number(vault.value)))
// Never move a pending creation to another vault without a fresh choice.
const choosing = ref(choices.value.length > 1)
watch(choices, (options) => {
  if (options.length > 1 || !selected.value)
    choosing.value = true
  if (!options.some(option => option.value === vault.value && !option.disabled))
    vault.value = undefined
})
const companion = computed(() => selected.value?.companion)
const edited = ref<string>()
const name = computed({
  get: () => edited.value ?? (companion.value?.name || (typeof website !== 'string' && website.relatedRpId) || websiteParts(website).domain),
  set: (value: string) => edited.value = value,
})
const lock = ref(true)
const verify = ref(false)
const locks = computed(() => !!companion.value?.locked && lock.value)
const optional = computed(() => selected.value?.verification === 'preferred' && !locks.value)
watch(vault, () => {
  lock.value = true
  verify.value = false
})
const canCreate = computed(() => name.value.trim() && choices.value.some(option => !option.disabled && option.value === vault.value))
</script>

<template>
  <SiteWindow :website="website" :top-website="topWebsite" :title="t('sitePasskeys.createTitle')" :working="working" @back="$emit('cancel')" @browser="$emit('browser')">
    <template #intro>
      <p class="mt-2 text-muted-foreground">
        {{ t(earlier ? 'sitePasskeys.another' : 'sitePasskeys.createText') }}
      </p>
    </template>
    <div class="grid grid-cols-1 gap-3">
      <p><span class="mr-2 text-small text-muted-foreground">{{ t('field.account') }}</span><bdi class="font-650">{{ userName }}</bdi></p>
      <Field :label="t('field.name')" required>
        <Input v-model="name" :disabled="working" />
      </Field>
      <p v-if="!choosing && selected">
        <span class="mr-2 text-small text-muted-foreground">{{ t('vault.label') }}</span><bdi>{{ choices[0]!.label }}</bdi>
      </p>
      <Field v-else :label="t('vault.label')">
        <Select v-model="vault" :options="choices" :disabled="working" />
      </Field>
      <Checkbox v-if="companion?.locked" v-model="lock" :disabled="working" :label="t('sitePasskeys.lockLike', { name: isolated(entryName(companion)) })" />
      <Checkbox v-if="optional" v-model="verify" :disabled="working" :label="t('sitePasskeys.confirmYou')" :hint="t('sitePasskeys.confirmYouHint')" />
      <p v-else-if="selected?.verification === 'required' || (locks && selected?.verification !== 'confirmed')">
        {{ t('sitePasskeys.needsPassword') }}
      </p>
    </div>
    <Problem :title="t('sitePasskeys.savingFailed')" :text="problem" />
    <template #action>
      <Button :disabled="!canCreate" :loading="working" @click="$emit('create', { vault: Number(vault), name: name.trim(), locks, ...optional && verify && { verify: true } })">
        {{ t('sitePasskeys.create') }}
      </Button>
    </template>
  </SiteWindow>
</template>
