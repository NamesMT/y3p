<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { CopiedVault } from '../keys/copied'
import { t } from '@local/locales'
import { computed } from 'vue'
import { contents } from '../backup/texts'
import CopyDone from '../keys/CopyDone.vue'
import NewVaultForm from '../keys/NewVaultForm.vue'
import Sheet from '../lib/Sheet.vue'
import { copyName } from './texts'

/** Makes a new vault of a backup. */
const { vault, counts, alone } = defineProps<{
  vault: string
  /** Its own vault is not here. */
  alone?: boolean
  savedAt: number | null
  counts: Record<EntryType, number>
  trash: number
  isOldPassword?: boolean
  working?: boolean
  problem?: string
  result?: CopiedVault | null
}>()
defineEmits<{
  create: [vault: { name: string, password: string, withTrash: boolean }]
  kit: []
  done: []
  cancel: []
}>()

const about = computed(() => {
  if (alone)
    return t('compare.separateAlone')
  const has = contents(counts)
  return has
    ? t('compare.separateAbout', { contents: has, vault })
    : t('compare.separateAboutEmpty', { vault })
})
</script>

<template>
  <CopyDone v-if="result" :result="result" @kit="$emit('kit')" @done="$emit('done')" />
  <Sheet v-else :title="t('compare.separateTitle')" :context="`${vault} · ${copyName('backup', savedAt)}`">
    <p>
      {{ about }}
    </p>
    <NewVaultForm
      :submit="t('start.createVault')"
      :name="t('compare.separateName', { vault })"
      :trash="trash"
      :trash-hint="t('compare.trashHint')"
      :is-old-password="isOldPassword"
      :working="working"
      :problem="problem"
      @create="vault => $emit('create', vault)"
      @cancel="$emit('cancel')"
    />
  </Sheet>
</template>
