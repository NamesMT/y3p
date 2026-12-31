<script setup lang="ts">
import type { EntryView } from '../model'
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { entryName } from '../entry/texts'
import { isolated } from '../lib/texts'
import SiteWindow from './SiteWindow.vue'

defineProps<{ website: PasskeyWebsite, topWebsite?: PasskeyWebsite | null, entry: EntryView }>()
defineEmits<{ done: [], browser: [] }>()
</script>

<template>
  <SiteWindow :website="website" :top-website="topWebsite" :title="t('sitePasskeys.existsTitle')" back="done" @back="$emit('done')" @browser="$emit('browser')">
    <p>{{ t('sitePasskeys.existsText', { name: isolated(entryName(entry)) }) }}</p>
  </SiteWindow>
</template>
