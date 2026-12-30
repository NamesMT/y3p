<script setup lang="ts">
import type { KitKind } from '@y3p/core'
import { t } from '@local/locales'
import { ref } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button } from '../parts'
import KitKinds from './KitKinds.vue'

/** A new vault is saved already, so there is no way back from here, only past the kit. */
defineProps<{
  vault: string
  /** One of the three steps for a new vault, and not a new kit for an old one */
  firstRun?: boolean
  /** The user only came to look: nothing changes if they go. */
  canCancel?: boolean
  working?: boolean
  problem?: string
}>()
defineEmits<{ make: [kind: KitKind], skip: [], cancel: [] }>()

const kind = ref<KitKind>('normal')
</script>

<template>
  <Sheet :title="t('kit.choose')" :context="firstRun ? t('start.step', { number: 2 }) : `${vault} · ${t('common.recoveryKit')}`">
    <p>{{ t('kit.about') }}</p>
    <KitKinds v-model="kind" />
    <Problem :title="t('keys.kitNotMade')" :text="problem" />
    <template #actions>
      <Button :loading="working" @click="$emit('make', kind)">
        {{ t('kit.make') }}
      </Button>
      <Button v-if="canCancel" kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
      <Button v-else kind="link" :disabled="working" @click="$emit('skip')">
        {{ t('common.skipForNow') }}
      </Button>
    </template>
  </Sheet>
</template>
