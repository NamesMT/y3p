<script setup lang="ts">
import { t } from '@local/locales'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'

defineProps<{
  vault: string
  /** The id of the kit that the new one replaced. It does not work any more, unless it is strict. */
  oldKit?: string
  /** The replaced one is strict: with the master password, it opens the vault for ever. */
  oldIsStrict?: boolean
}>()
defineEmits<{ back: [], skip: [] }>()
</script>

<template>
  <Sheet :title="t('kit.skip')" :context="`${vault} · ${t('common.recoveryKit')}`">
    <Notice warning :title="oldIsStrict ? t('kit.newNotSaved') : t('kit.canLose')">
      {{ oldKit
        ? t(oldIsStrict ? 'kit.skipStrict' : 'kit.skipReplaced', { id: oldKit, vault })
        : t('kit.skipFirst', { vault }) }}
      <template #actions>
        <Button kind="quiet" data-back @click="$emit('back')">
          {{ t('kit.backToKit') }}
        </Button>
        <Button kind="link" @click="$emit('skip')">
          {{ t('kit.skipNow') }}
        </Button>
      </template>
    </Notice>
    <p>{{ t(oldKit ? 'kit.marked' : 'kit.staysMarked', { vault }) }}</p>
  </Sheet>
</template>
