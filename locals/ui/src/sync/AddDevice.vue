<script setup lang="ts">
import type { PairingView, StorageType } from '../model'
import { t } from '@local/locales'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button } from '../parts'
import CodeSteps from './CodeSteps.vue'
import { useTimeLeft } from './values'

/** The two things that another device needs. They go two ways, so that one of them alone is of no use. */
const { pairing, storage } = defineProps<{
  vault: string
  storage: StorageType
  /** `null` while it is made: the vault is uploaded and read back first. */
  pairing: PairingView | null
  problem?: { title: string, text: string } | null
}>()
defineEmits<{ copy: [], save: [], again: [], done: [] }>()

const { left, isOver } = useTimeLeft(() => pairing?.ends)
</script>

<template>
  <Sheet :title="t('sync.add')" :context="t('sync.context', { vault })">
    <Problem v-if="problem" :title="problem.title" :text="problem.text" />
    <p v-else-if="!pairing" role="status">
      {{ t('syncSetup.uploadingBack', { vault }) }}
    </p>
    <template v-else-if="isOver">
      <p>{{ t('syncSetup.pairingOver') }}</p>
    </template>
    <template v-else>
      <CodeSteps
        :given="pairing"
        kind="pairing"
        :vault="vault"
        :storage="storage"
        :left="left"
        @copy="$emit('copy')"
        @save="$emit('save')"
      >
        <li>
          <h2 class="font-650">
            {{ t('syncSetup.step3', { vault }) }}
          </h2>
        </li>
      </CodeSteps>
      <p class="text-small text-muted-foreground">
        {{ t('syncSetup.onlyYours') }}
      </p>
    </template>
    <template #actions>
      <Button v-if="problem || isOver" @click="$emit('again')">
        {{ problem ? t('common.tryAgain') : t('syncSetup.newCode') }}
      </Button>
      <Button :kind="problem || isOver || !pairing ? 'quiet' : 'main'" data-back @click="$emit('done')">
        {{ pairing ? t('common.done') : t('common.cancel') }}
      </Button>
    </template>
  </Sheet>
</template>
