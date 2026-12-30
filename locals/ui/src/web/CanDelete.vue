<script setup lang="ts">
import type { Installation } from './texts'
import { t } from '@local/locales'
import { computed } from 'vue'
import T from '../lib/T.vue'
import { Button, Notice } from '../parts'
import { safariSteps } from './texts'

/** Stays as long as nothing could bring the vault back, so nobody can close it. */
const { missing, installation } = defineProps<{
  /** `kit`: the vault is synced, but nobody could open the copy. */
  missing: 'copy' | 'kit'
  installation: Installation
  /** Sync is not set up, and could be. */
  canSync?: boolean
}>()
defineEmits<{ sync: [], export: [], kit: [] }>()

const steps = computed(() => safariSteps(installation))
</script>

<template>
  <Notice :title="t('web.canDelete')">
    <p>
      {{ missing === 'kit' ? t('web.canDeleteNoKit') : steps ? t('web.canDeleteSoon') : t('web.canDeleteAbout') }}
    </p>
    <p v-if="steps" class="mt-1.5">
      <T k="web.installLater" :v="{ steps }" />
    </p>
    <template #actions>
      <Button v-if="missing === 'kit'" kind="quiet" @click="$emit('kit')">
        {{ t('common.saveKit') }}
      </Button>
      <template v-else>
        <Button v-if="canSync" kind="quiet" @click="$emit('sync')">
          {{ t('sync.setUp') }}
        </Button>
        <Button kind="quiet" @click="$emit('export')">
          {{ t('common.exportBackup') }}
        </Button>
      </template>
    </template>
  </Notice>
</template>
