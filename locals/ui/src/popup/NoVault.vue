<script setup lang="ts">
import { t } from '@local/locales'
import Sheet from '../lib/Sheet.vue'
import { Button } from '../parts'

/** Before there is a vault. The first run is in the full page, because the popup can close at any moment. */
defineEmits<{ openPage: [] }>()
</script>

<template>
  <Sheet :title="t('start.welcome')">
    <p>{{ t('popup.noVault') }}</p>
    <template #actions>
      <Button @click="$emit('openPage')">
        {{ t('popup.setUp') }}
      </Button>
    </template>
  </Sheet>
</template>
