<script setup lang="ts">
import type { KeysSaved, KitView } from '../model'
import { t } from '@local/locales'
import { ref } from 'vue'
import NewPassword from '../first-run/NewPassword.vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice, RadioCard, RadioCards } from '../parts'
import KeysDone from './KeysDone.vue'

/** Asks why first, because a new password locks out nobody who has an old copy of the vault. */
defineProps<{
  vault: string
  kit: KitView | null
  working?: boolean
  /** Why the last try failed, also one to change the copy that is left. Nothing before each new one. */
  problem?: string
  /** Only after it was saved */
  result?: KeysSaved | null
}>()
defineEmits<{
  change: [password: string]
  /** Copy everything to a new vault instead. */
  newVault: []
  export: []
  /** Try to change the copy that is left. */
  again: []
  done: []
  cancel: []
}>()

const step = ref<'why' | 'advice' | 'form'>('why')
const why = ref<'other' | 'known'>()
</script>

<template>
  <KeysDone v-if="result" :title="t('keys.passwordChanged')" :vault="vault" what="password" :result="result" :working="working" :problem="problem" @export="$emit('export')" @again="$emit('again')" @done="$emit('done')">
    <Notice v-if="result.deleted === null" warning :title="t('keys.copiesUnknown')">
      {{ t('keys.copiesUnknownAbout') }}
    </Notice>
    <p>{{ t('keys.changedAbout', { kit: kit?.kind ?? 'none', vault }) }}</p>
  </KeysDone>

  <Sheet v-else-if="step === 'why'" :title="t('keys.whyPassword')" :context="`${vault} · ${t('common.masterPassword')}`">
    <RadioCards v-model="why" :label="t('keys.reason')" class="grid gap-3.5">
      <RadioCard plain value="other" :label="t('keys.another')" :hint="t('keys.anotherPasswordHint')" />
      <RadioCard plain value="known" :label="t('keys.passwordKnown')" :hint="t('keys.passwordKnownHint')" />
    </RadioCards>
    <template #actions>
      <Button :disabled="!why" @click="step = why === 'known' ? 'advice' : 'form'">
        {{ t('common.continue') }}
      </Button>
      <Button kind="quiet" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>

  <Sheet v-else-if="step === 'advice'" :title="t('keys.passwordNotEnough')" :context="`${vault} · ${t('common.masterPassword')}`">
    <p>{{ t('keys.passwordNotEnoughAbout', { vault }) }}</p>
    <p>{{ t('keys.adviceKnown') }}</p>
    <template #actions>
      <Button @click="$emit('newVault')">
        {{ t('keys.copyAll') }}
      </Button>
      <Button kind="quiet" @click="step = 'form'">
        {{ t('keys.onlyPassword') }}
      </Button>
      <Button kind="link" @click="step = 'why'">
        {{ t('common.back') }}
      </Button>
    </template>
  </Sheet>

  <Sheet v-else :title="t('keys.choosePassword')" :context="`${vault} · ${t('common.masterPassword')}`">
    <p>{{ t('keys.chooseAbout', { kit: kit?.kind ?? 'none' }) }}</p>
    <NewPassword :submit="t('common.changePassword')" :working="working" @submit="password => $emit('change', password)">
      <Problem :title="t('keys.passwordNotChanged')" :text="problem" />
      <template #actions>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </template>
    </NewPassword>
  </Sheet>
</template>
