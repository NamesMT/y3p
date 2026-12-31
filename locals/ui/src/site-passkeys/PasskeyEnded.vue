<script setup lang="ts">
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import SiteWindow from './SiteWindow.vue'

defineProps<{ website: PasskeyWebsite, why: 'time' | 'pageGone' | 'savedOnly' }>()
defineEmits<{ close: [] }>()
</script>

<template>
  <SiteWindow :website="website" :title="t(why === 'time' ? 'sitePasskeys.timeOver' : why === 'pageGone' ? 'sitePasskeys.pageGone' : 'sitePasskeys.savedTitle')" back="close" @back="$emit('close')">
    <p>{{ t(why === 'savedOnly' ? 'sitePasskeys.savedOnly' : 'sitePasskeys.tryThere') }}</p>
  </SiteWindow>
</template>
