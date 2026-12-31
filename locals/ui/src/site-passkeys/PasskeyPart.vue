<script setup lang="ts">
import type { EntryView, SitePasskeyView } from '../model'
import { t } from '@local/locales'
import { entryName } from '../entry/texts'
import { dateText } from '../lib/texts'
import { Button } from '../parts'
import SiteName from './SiteName.vue'

defineProps<{ passkey?: SitePasskeyView | null, companions?: readonly EntryView[] }>()
defineEmits<{ open: [entry: EntryView] }>()
</script>

<template>
  <div v-if="passkey" class="wrap-anywhere">
    <h3 class="font-650">
      {{ t('sitePasskeys.inEntry') }}
    </h3>
    <SiteName :website="passkey.rpId" />
    <p v-if="passkey.userName">
      <bdi>{{ passkey.userName }}</bdi>
    </p>
    <p v-if="passkey.createdAt" class="text-small text-muted-foreground">
      {{ t('sitePasskeys.createdOn', { date: dateText(passkey.createdAt) }) }}
    </p>
    <p v-if="passkey.isUnknown" class="mt-1 text-warning">
      {{ t('sitePasskeys.unreadable') }}
    </p>
  </div>
  <div v-if="companions?.length" class="wrap-anywhere">
    <h3 class="font-650">
      {{ t('sitePasskeys.sameAccount') }}
    </h3>
    <div v-for="entry in companions" :key="entry.id" class="flex flex-wrap items-baseline gap-x-2">
      <span>{{ t(entry.sitePasskey ? 'sitePasskeys.inEntry' : 'field.password') }}</span>
      <Button kind="link" @click="$emit('open', entry)">
        <bdi>{{ entryName(entry) }}</bdi>
      </Button>
    </div>
  </div>
</template>
