<script setup lang="ts">
import type { KeysSaved } from '../model'
import { t } from '@local/locales'
import NewPassword from '../first-run/NewPassword.vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'
import KeysDone from './KeysDone.vue'

/** After a vault was opened with a normal kit: its master password is probably forgotten. */
defineProps<{
  vault: string
  working?: boolean
  /** Why the last try failed, also one to change the copy that is left. Nothing before each new one. */
  problem?: string
  /** Only after it was saved */
  result?: KeysSaved | null
}>()
defineEmits<{
  change: [password: string]
  export: []
  /** Try to change the copy that is left. */
  again: []
  done: []
  later: []
}>()
</script>

<template>
  <KeysDone v-if="result" :title="result.deleted === null ? t('keys.setSaved') : t('keys.passwordChanged')" :no-export="result.deleted === null" :vault="vault" what="password" :result="result" :working="working" :problem="problem" @export="$emit('export')" @again="$emit('again')" @done="$emit('done')">
    <Notice v-if="result.deleted === null" warning :title="t('keys.setUnknown')">
      {{ t('keys.setUnknownAbout') }}
    </Notice>
    <p v-else>
      {{ t('keys.setDone', { vault }) }}
    </p>
  </KeysDone>
  <Sheet v-else :title="t('keys.set')" :context="vault">
    <p>{{ t('keys.setAbout', { vault }) }}</p>
    <NewPassword :submit="t('keys.setPassword')" :working="working" @submit="password => $emit('change', password)">
      <Problem :title="t('keys.setCheck')" :text="problem" />
      <template #actions>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('later')">
          {{ t('common.notNow') }}
        </Button>
      </template>
    </NewPassword>
  </Sheet>
</template>
