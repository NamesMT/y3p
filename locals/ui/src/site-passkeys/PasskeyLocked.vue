<script setup lang="ts">
import type { LockAfter, VaultView } from '../model'
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import T from '../lib/T.vue'
import LockScreen from '../lock/LockScreen.vue'
import { Button } from '../parts'
import RelatedDomain from './RelatedDomain.vue'
import { useSafeWindow } from './safe'
import SiteName from './SiteName.vue'

defineProps<{
  website: PasskeyWebsite
  topWebsite?: PasskeyWebsite | null
  vaults: readonly VaultView[]
  current: number
  unlocking?: boolean
  wrong?: boolean
  wait?: number
  problem?: string
  passkey?: 'ready' | 'due' | 'unknown' | null
}>()
defineEmits<{
  unlock: [password: string]
  passkey: []
  switch: [number: number]
  recover: []
  browser: []
  cancel: []
}>()
const lockAfter = defineModel<LockAfter>('lockAfter', { required: true })
useSafeWindow()
</script>

<template>
  <main class="h-dvh" @keydown.esc="!unlocking && !$event.defaultPrevented && $emit('cancel')">
    <LockScreen
      v-model:lock-after="lockAfter" :vaults="vaults" :current="current" :unlocking="unlocking" :wrong="wrong" :wait="wait" :problem="problem" :passkey="passkey"
      @unlock="$emit('unlock', $event)" @passkey="$emit('passkey')" @switch="$emit('switch', $event)" @recover="$emit('recover')"
    >
      <template #request>
        <p class="mt-2 wrap-anywhere">
          <T k="sitePasskeys.asking" :v="{ website: typeof website === 'string' ? website : website.host }">
            <template #site>
              <SiteName :website="website" />
            </template>
          </T>
        </p>
        <RelatedDomain :website="website" />
        <p v-if="topWebsite" class="mt-1 wrap-anywhere">
          <T k="sitePasskeys.inFrame" :v="{ topWebsite: typeof topWebsite === 'string' ? topWebsite : topWebsite.host }">
            <template #site>
              <SiteName :website="topWebsite" />
            </template>
          </T>
        </p>
      </template>
      <template #alternative>
        <Button kind="quiet" :disabled="unlocking" @click="$emit('browser')">
          {{ t('sitePasskeys.useBrowser') }}
        </Button>
        <Button kind="link" :disabled="unlocking" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </template>
    </LockScreen>
  </main>
</template>
