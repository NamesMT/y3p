<script setup lang="ts">
import { t } from '@local/locales'
import { computed } from 'vue'
import Problem from '../lib/Problem.vue'
import { isolated } from '../lib/texts'
import { Button, Dialog } from '../parts'
import OwnerForm from './OwnerForm.vue'

/** Asks before the extra lock of an entry goes for good, with what `AskForEntry` asks. */
const { name } = defineProps<{
  /** Of the entry. Empty if it has none. */
  name: string
  vaultName: string
  /** A secret was changed on two devices: the user picks one first. */
  hasConflict?: boolean
  hasPasskey?: boolean
  canUseKit?: boolean
  isBusy?: boolean
  /** What was given is right, and the entry is being changed: that can't be cancelled any more. */
  isFinal?: boolean
  /** Why the last try failed. Nothing before each new one. */
  error?: string
  /** Why the lock is still there although `error` is empty */
  problem?: string
}>()
defineEmits<{
  password: [password: string]
  kit: [code: string]
  passkey: []
  versions: []
  cancel: []
}>()

const title = computed(() => name
  ? t('locked.removeTitle', {
      name: isolated(name),
    })
  : t('locked.removeTitleUnnamed'))
</script>

<template>
  <Dialog open :fixed="isFinal" :title="title" :description="t(hasConflict ? 'locked.removeConflict' : 'locked.removeAbout')" @update:open="$emit('cancel')">
    <Problem :title="t('locked.notRemoved')" :text="problem" />
    <OwnerForm
      v-if="!hasConflict"
      :vault-name="vaultName"
      :submit="t('locked.remove')"
      :has-passkey="hasPasskey"
      :can-use-kit="canUseKit"
      :is-busy="isBusy"
      :is-final="isFinal"
      :error="error"
      @password="password => $emit('password', password)"
      @kit="code => $emit('kit', code)"
      @passkey="$emit('passkey')"
      @cancel="$emit('cancel')"
    />
    <div v-else class="flex flex-wrap gap-2.5">
      <Button @click="$emit('versions')">
        {{ t('entry.compare') }}
      </Button>
      <Button kind="quiet" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </div>
  </Dialog>
</template>
