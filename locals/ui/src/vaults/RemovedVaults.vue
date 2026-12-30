<script setup lang="ts">
import type { RemovedVaultView } from '../model'
import { t } from '@local/locales'
import { ref, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { dateText } from '../lib/texts'
import { vaultName } from '../lock/texts'
import { AlertAction, AlertDialog, Button } from '../parts'
import { deletingText } from './texts'

const { vaults } = defineProps<{ vaults: RemovedVaultView[], working?: boolean, problem?: string }>()
defineEmits<{
  putBack: [number: number]
  /** Instead of `putBack`, if the same vault is in use again */
  compare: [number: number]
  deleteForGood: [number: number]
  back: []
}>()

function datesOf({ removedAt, changedAt }: RemovedVaultView): string {
  return [
    t('vaults.removedOn', {
      date: dateText(removedAt),
    }),
    changedAt !== null && t('vaults.changedOn', {
      date: dateText(changedAt),
    }),
  ].filter(Boolean).join(' · ')
}

const asked = ref<RemovedVaultView>()
const asks = ref(false)
function ask(vault: RemovedVaultView) {
  asked.value = vault
  asks.value = true
}

// The button with the focus goes with its vault.
const sheet = useTemplateRef('sheet')
watch(() => vaults.length, () => {
  if (document.activeElement === document.body)
    sheet.value?.focus()
}, { flush: 'post' })
</script>

<template>
  <Sheet ref="sheet" :title="t('vaults.removedTitle')" :context="t('vaults.manage')">
    <p v-if="!vaults.length">
      {{ t('vaults.noneRemoved') }}
    </p>
    <template v-else>
      <p>{{ t('vaults.removedAbout') }}</p>
      <ul class="border-t">
        <li v-for="vault in vaults" :key="vault.number" class="flex flex-wrap items-center gap-3 border-b py-3">
          <div class="min-w-35 flex-1">
            <b class="font-650 wrap-anywhere">{{ vaultName(vault) }}</b>
            <p class="text-small text-muted-foreground">
              {{ datesOf(vault) }}
            </p>
            <p v-if="vault.inUse" class="text-small text-muted-foreground">
              {{ t('vaults.inUse') }}
            </p>
          </div>
          <div class="flex flex-wrap gap-2.5">
            <Button v-if="vault.inUse" kind="quiet" :disabled="working" :aria-label="t('vaults.compareOne', { vault: vaultName(vault) })" @click="$emit('compare', vault.number)">
              {{ t('vaults.compare') }}
            </Button>
            <Button v-else kind="quiet" :disabled="working" :aria-label="t('vaults.putBackOne', { vault: vaultName(vault) })" @click="$emit('putBack', vault.number)">
              {{ t('common.putBack') }}
            </Button>
            <Button kind="danger" :disabled="working" :aria-label="t('vaults.deleteOne', { vault: vaultName(vault) })" @click="ask(vault)">
              {{ t('vaults.delete') }}
            </Button>
          </div>
        </li>
      </ul>
    </template>
    <Problem :title="t('vaults.notChanged')" :text="problem" />
    <template #actions>
      <Button kind="quiet" data-back @click="$emit('back')">
        {{ t('common.back') }}
      </Button>
    </template>
    <AlertDialog
      v-if="asked"
      v-model:open="asks"
      :title="t('vaults.deleteTitle', { vault: vaultName(asked) })"
      :description="deletingText(asked)"
      :cancel="t('vaults.keepIt')"
    >
      <template #actions>
        <AlertAction kind="danger" @click="$emit('deleteForGood', asked.number)">
          {{ t('vaults.delete') }}
        </AlertAction>
      </template>
    </AlertDialog>
  </Sheet>
</template>
