<script setup lang="ts">
import type { FittingPasskey } from '../model'
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import EntryTile from '../entry/EntryTile.vue'
import { entryName } from '../entry/texts'
import Problem from '../lib/Problem.vue'
import { dateText, isolated } from '../lib/texts'
import { Button, Checkbox, RadioCard, RadioCards } from '../parts'
import SiteWindow from './SiteWindow.vue'

const { passkeys } = defineProps<{
  website: PasskeyWebsite
  topWebsite?: PasskeyWebsite | null
  passkeys: readonly FittingPasskey[]
  working?: boolean
  problem?: string
}>()
defineEmits<{ signIn: [passkey: FittingPasskey, verify: boolean], browser: [], cancel: [] }>()

const id = ({ vault, entry }: FittingPasskey) => `${vault}-${entry.id}`
const choice = ref(passkeys[0] && id(passkeys[0]))
const selected = computed(() => passkeys.find(key => id(key) === choice.value))
const verify = ref(false)
const choosing = ref(passkeys.length > 1)
watch(() => passkeys.length, (count) => {
  if (count > 1)
    choosing.value = true
})
watch(selected, (key, before) => {
  if (!key) {
    choice.value = undefined
    choosing.value = true
  }
  if (!key || !before || id(key) !== id(before))
    verify.value = false
})
const verification = computed(() => selected.value?.verification ?? 'preferred')
const required = computed(() => verification.value !== 'confirmed' && (verification.value === 'required' || !!selected.value?.entry.locked || !!selected.value?.entry.sealed.includes('sitePasskey')))

function account({ entry }: FittingPasskey) {
  return entry.sitePasskey?.userName || entry.account || entryName(entry)
}
function about({ entry, vaultName }: FittingPasskey) {
  return [
    vaultName && isolated(vaultName),
    entry.sitePasskey?.createdAt && t('sitePasskeys.createdOn', {
      date: dateText(entry.sitePasskey.createdAt),
    }),
    entry.locked && t('locked.name'),
  ].filter(Boolean).join(' · ')
}
</script>

<template>
  <SiteWindow :website="website" :top-website="topWebsite" :title="t('sitePasskeys.signInTitle')" :working="working" @back="$emit('cancel')" @browser="$emit('browser')">
    <div v-if="!choosing && selected" class="flex items-center gap-3">
      <EntryTile :entry="selected.entry" />
      <div class="min-w-0">
        <bdi class="font-650">{{ account(selected) }}</bdi>
        <p class="text-small text-muted-foreground">
          {{ about(selected) }}
        </p>
      </div>
    </div>
    <div v-else>
      <p class="mb-1.5">
        {{ t('sitePasskeys.chooseAccount') }}
      </p>
      <RadioCards v-model="choice" :label="t('sitePasskeys.chooseAccount')" class="grid gap-2" :inert="working">
        <RadioCard v-for="key in passkeys" :key="id(key)" :value="id(key)" :label="isolated(account(key))" :hint="about(key)" />
      </RadioCards>
    </div>
    <p v-if="required">
      {{ t('sitePasskeys.needsPassword') }}
    </p>
    <Checkbox v-else-if="verification === 'preferred'" v-model="verify" :disabled="working" :label="t('sitePasskeys.confirmYou')" :hint="t('sitePasskeys.confirmYouHint')" />
    <Problem :title="t('common.somethingWrong')" :text="problem" />
    <template #action>
      <Button :disabled="!selected" :loading="working" @click="selected && $emit('signIn', selected, required || (verification === 'preferred' && verify))">
        {{ t('sync.signIn') }}
      </Button>
    </template>
  </SiteWindow>
</template>
