<script setup lang="ts">
import type { StorageType } from '../model'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice, RadioCard, RadioCards } from '../parts'
import { cloudOf } from './clouds'

/** Ends sync, here or for all devices. The vault on this computer always stays. */
const { storage, working, first = 'here' } = defineProps<{
  vault: string
  storage: StorageType
  /** What is chosen at the start */
  first?: 'here' | 'everywhere' | 'delete'
  /** There is no saved kit with an export of its own. */
  notBackedUp?: boolean
  /** Where the vault was before, if its files are still there */
  old?: string | null
  working?: boolean
  problem?: { title: string, text: string } | null
}>()
const emit = defineEmits<{ stop: [how: 'here' | 'everywhere' | 'delete'], cancel: [] }>()

const how = ref<'here' | 'everywhere' | 'delete'>(first)
const cloud = computed(() => cloudOf(storage))
function stop() {
  if (!working)
    emit('stop', how.value)
}
</script>

<template>
  <Sheet :title="t('sync.stop')" :context="t('sync.context', { vault })">
    <p>
      {{ t('syncSetup.stopAbout', { vault }) }}
    </p>
    <RadioCards v-model="how" :label="t('syncSetup.where')" class="grid gap-2.5">
      <RadioCard value="here" :label="t('syncSetup.stopHere')" :hint="t('syncSetup.stopHereHint')" />
      <RadioCard v-if="storage === 'server'" value="everywhere" :label="t('syncSetup.stopAll')" :hint="t('syncSetup.stopAllHint')" />
      <RadioCard value="delete" :label="t('syncSetup.stopDelete')" :hint="t('syncSetup.stopDeleteHint')" />
    </RadioCards>
    <Notice v-if="how === 'delete' && notBackedUp" warning :title="t('syncSetup.noFileTitle')">
      {{ t('syncSetup.noFileText', { vault }) }}
    </Notice>
    <Notice v-if="how === 'delete' && storage === 's3'" warning :title="t('syncSetup.uploadAgainTitle')">
      {{ t('syncSetup.uploadAgain') }}
    </Notice>
    <Notice v-if="how === 'delete' && cloud" warning :title="t('syncSetup.uploadAgainTitle')">
      {{ t('syncSetup.uploadAgainCloud') }}
    </Notice>
    <p v-if="how === 'delete' && cloud">
      {{ t('syncSetup.toTrash', { cloud: cloud.name }) }}
    </p>
    <p v-if="cloud">
      {{ t('syncSetup.takeBack', { owner: cloud.owner, address: cloud.access }) }}
    </p>
    <Notice v-if="old" :title="t('syncSetup.oldStayTitle')">
      {{ t('syncSetup.oldStay', { vault, old }) }}
    </Notice>
    <Problem :title="problem?.title ?? ''" :text="problem?.text" />
    <template #actions>
      <Button :kind="how === 'delete' ? 'danger' : 'main'" :loading="working" @click="stop">
        {{ how === 'delete' ? t('syncSetup.stopAndDelete') : t('sync.stop') }}
      </Button>
      <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>
</template>
