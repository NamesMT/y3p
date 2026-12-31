<script setup lang="ts">
import type { Locked } from './useLocked'
import { AskForEntry, LockEntry, RemoveLock } from '@local/ui'
import { computed } from 'vue'

/** The question of `useLocked`, in front of everything else. */
const { locked } = defineProps<{ locked: Locked }>()
const emit = defineEmits<{
  /** The user wants to pick a version of this entry first. */
  versions: [entry: string]
}>()
const { question, working, changing, wrong, failed, result, lockTogether } = locked

const shared = computed(() => question.value && {
  name: question.value.name,
  vaultName: question.value.vaultName,
  hasPasskey: question.value.hasPasskey,
  canUseKit: question.value.canUseKit,
  isBusy: working.value,
  isFinal: changing.value,
  error: wrong.value?.(),
  onPassword: locked.withPassword,
  onKit: locked.withKit,
  onPasskey: locked.withPasskey,
  onCancel: locked.giveUp,
})
function toVersions() {
  const { entry } = question.value!
  locked.giveUp()
  emit('versions', entry!)
}
</script>

<template>
  <template v-if="question && shared">
    <AskForEntry v-if="question.type === 'ask'" :key="question.turn" v-bind="shared" :host="question.host" :website="question.website" :account="question.account" :count="question.count" :only-kit="question.onlyKit" />
    <LockEntry v-else-if="question.type === 'lock'" :key="`lock ${question.turn}`" v-bind="shared" v-model:lock-together="lockTogether" :companion="question.companion" :has-site-passkey="question.hasSitePasskey" :result="result" :problem="failed?.()" @delete-copies="locked.deleteCopies" @done="locked.done" />
    <RemoveLock v-else :key="`remove ${question.turn}`" v-bind="shared" :has-conflict="locked.hasConflict(question)" :problem="failed?.()" @versions="toVersions" />
  </template>
</template>
