<script setup lang="ts">
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { computed } from 'vue'
import { websiteParts } from './website'

const { website } = defineProps<{ website: PasskeyWebsite }>()
const parts = computed(() => websiteParts(website))
</script>

<template>
  <bdi dir="ltr" class="font-normal text-muted-foreground wrap-anywhere">{{ parts.prefix }}<strong class="font-650 text-foreground">{{ parts.domain }}</strong>{{ parts.suffix }}</bdi>
  <span v-if="typeof website !== 'string' && website.relatedRpId" class="mt-1 block text-base">
    {{ t('sitePasskeys.passkeyFor') }} <bdi dir="ltr">{{ website.relatedRpId }}</bdi>
  </span>
</template>
