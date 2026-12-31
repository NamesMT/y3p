<script setup lang="ts">
import { t } from '@local/locales'
import { isolated } from '../lib/texts'
import { Notice } from '../parts'

/** What a file has and no entry can take, as it is called there */
defineProps<{ columns?: readonly string[] }>()
</script>

<template>
  <Notice v-if="columns?.length" id="unread" warning :title="t('import.unreadTitle')">
    <p class="font-semibold wrap-anywhere">
      {{ columns.map(isolated).join(', ') }}
    </p>
    {{ t('import.unreadAbout') }}
  </Notice>
</template>
