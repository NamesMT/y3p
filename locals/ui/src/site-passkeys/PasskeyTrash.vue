<script setup lang="ts">
import type { EntryView } from '../model'
import { t } from '@local/locales'
import { isPasskeyOnly } from './entry'

defineProps<{ entry: EntryView, companions?: readonly EntryView[] }>()
</script>

<template>
  <div v-if="entry.sitePasskey || companions?.length" class="grid gap-1 wrap-anywhere">
    <p v-if="entry.sitePasskey" class="font-650">
      {{ t('sitePasskeys.trashHasPasskey') }}
    </p>
    <p v-if="companions?.some(other => other.sitePasskey)">
      {{ t('sitePasskeys.trashStays') }}
    </p>
    <p v-if="companions?.some(other => !isPasskeyOnly(other))">
      {{ t('sitePasskeys.loginStays') }}
    </p>
  </div>
</template>
