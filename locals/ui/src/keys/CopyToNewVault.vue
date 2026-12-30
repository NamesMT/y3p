<script setup lang="ts">
import type { CopiedVault } from './copied'
import { t } from '@local/locales'
import Sheet from '../lib/Sheet.vue'
import { Notice } from '../parts'
import CopyDone from './CopyDone.vue'
import NewVaultForm from './NewVaultForm.vue'

/**
 * For somebody whose password or kit may be known. After `create`, `result` says what was copied. Then come the
 * kit and backup of the new vault, and then this page again to remove the old one.
 */
defineProps<{
  vault: string
  /** How many are in it, without the trash */
  entries: number
  trash: number
  /** Unsaved forms. They stay where they are. */
  drafts?: number
  /** The password that was typed is that of the old vault. `false` before each new try. */
  isOldPassword?: boolean
  working?: boolean
  problem?: string
  result?: CopiedVault | null
}>()
defineEmits<{
  create: [vault: { name: string, password: string, withTrash: boolean }]
  kit: []
  /** Goes to `RemoveVault`. */
  remove: []
  done: []
  cancel: []
}>()
</script>

<template>
  <CopyDone v-if="result" :result="result" :old-vault="vault" @kit="$emit('kit')" @remove="$emit('remove')" @done="$emit('done')" />
  <Sheet v-else :title="t('keys.copyAll')" :context="vault">
    <p>{{ t('keys.copyAbout', { vault, number: entries }) }}</p>
    <Notice v-if="drafts" warning :title="t('keys.formsStay', { number: drafts })">
      {{ t('keys.formsStayAbout', { number: drafts, vault }) }}
    </Notice>
    <NewVaultForm
      :submit="t('keys.createAndCopy')"
      :name="`${vault} 2`"
      :trash="trash"
      :trash-hint="t('keys.trashStays', { vault })"
      :is-old-password="isOldPassword"
      :working="working"
      :problem="problem"
      @create="vault => $emit('create', vault)"
      @cancel="$emit('cancel')"
    />
  </Sheet>
</template>
