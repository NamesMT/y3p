<script setup lang="ts">
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { Button } from '../parts'
import RelatedDomain from './RelatedDomain.vue'
import { useSafeButtons } from './safe'
import SiteName from './SiteName.vue'

defineProps<{
  website: PasskeyWebsite
  /** Only Chrome can catch a request on reload. */
  state: 'signIn' | 'ready' | 'reload' | 'missed' | 'other'
}>()
defineEmits<{ signIn: [], reload: [] }>()
const safe = useSafeButtons()
</script>

<template>
  <section class="grid grid-cols-1 gap-2 border-b px-edge py-3 wrap-anywhere" @click.capture="safe" @keydown.capture="safe" @keyup.capture="safe">
    <h2>
      <SiteName :website="website" />
    </h2>
    <RelatedDomain :website="website" />
    <Button v-if="state === 'signIn'" @click="$emit('signIn')">
      {{ t('sitePasskeys.signInTitle') }}
    </Button>
    <template v-else-if="state === 'reload'">
      <p>{{ t('sitePasskeys.popupReload') }}</p>
      <Button kind="quiet" @click="$emit('reload')">
        {{ t('sitePasskeys.reload') }}
      </Button>
    </template>
    <p v-else>
      {{ t(state === 'missed' ? 'sitePasskeys.popupMissed' : state === 'other' ? 'sitePasskeys.popupOther' : 'sitePasskeys.popupReady') }}
    </p>
  </section>
</template>
