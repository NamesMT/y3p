<script setup lang="ts">
import type { PasskeyWebsite } from './website'
import T from '../lib/T.vue'

defineProps<{ website: PasskeyWebsite }>()
</script>

<template>
  <span v-if="typeof website !== 'string' && website.relatedRpId" class="mt-1 block wrap-anywhere">
    <T k="sitePasskeys.passkeyFor" :v="{ rpId: website.relatedRpId }">
      <template #site="{ text }">
        <bdi dir="ltr">{{ text }}</bdi>
      </template>
    </T>
  </span>
</template>
