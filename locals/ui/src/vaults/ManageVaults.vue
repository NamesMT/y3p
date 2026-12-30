<script setup lang="ts">
import type { VaultView } from '../model'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import { backupText } from '../backup/texts'
import RenameDialog from '../lib/RenameDialog.vue'
import { numberText, vaultName } from '../lock/texts'
import VaultShape from '../lock/VaultShape.vue'
import { Button } from '../parts'

/** All vaults of this device. A page of the settings. */
const { vaults, working = false, problem } = defineProps<{
  vaults: VaultView[]
  /** How many are in "Removed vaults" */
  removed: number
  /** While a new name is saved */
  working?: boolean
  /** Why it was not saved. Nothing before each new try. */
  problem?: string
}>()
defineEmits<{
  create: []
  restore: []
  join: []
  rename: [number: number, name: string]
  remove: [number: number]
  showRemoved: []
}>()

const own = computed(() => vaults.filter(({ removed }) => !removed))

function stateOf({ open, readOnly, backup }: VaultView): string {
  if (!open)
    return t('vaults.lockedAbout')
  return `${t('vaults.state', {
    state: readOnly ? 'readOnly' : 'open',
  })} · ${backupText(backup)}`
}

const renamed = ref<VaultView>()
const isOpen = ref(false)
function start(vault: VaultView) {
  renamed.value = vault
  isOpen.value = true
}
</script>

<template>
  <div class="grid gap-4">
    <ul class="border-t">
      <li v-for="vault in own" :key="vault.number" class="flex flex-wrap items-center gap-3 border-b py-3">
        <VaultShape v-if="own.length > 1" :number="vault.number" class="size-4 shrink-0" />
        <div class="min-w-35 flex-1">
          <b class="font-650 wrap-anywhere">{{ vaultName(vault) }}</b>{{ ' ' }}
          <span v-if="vault.name !== null && own.length > 1" class="text-small text-muted-foreground">{{ numberText(vault.number) }}</span>
          <p class="text-small text-muted-foreground">
            {{ stateOf(vault) }}
          </p>
        </div>
        <div class="flex flex-wrap gap-2.5">
          <Button v-if="vault.open && !vault.readOnly" kind="quiet" :aria-label="t('vaults.renameOne', { vault: vaultName(vault) })" @click="start(vault)">
            {{ t('common.rename') }}
          </Button>
          <Button kind="quiet" :aria-label="t('common.removeVault', { vault: vaultName(vault) })" @click="$emit('remove', vault.number)">
            {{ t('common.remove') }}
          </Button>
        </div>
      </li>
    </ul>
    <div class="flex flex-wrap items-center gap-2.5">
      <Button @click="$emit('create')">
        {{ t('start.create') }}
      </Button>
      <Button kind="quiet" @click="$emit('restore')">
        {{ t('start.restore') }}
      </Button>
      <Button kind="quiet" @click="$emit('join')">
        {{ t('start.join') }}
      </Button>
    </div>
    <div v-if="removed" class="flex flex-wrap items-center justify-between gap-3 border-t pt-3">
      <p>{{ t('vaults.stillHere', { number: removed }) }}</p>
      <Button kind="link" @click="$emit('showRemoved')">
        {{ t('vaults.removedTitle') }}
      </Button>
    </div>
    <RenameDialog
      v-model:open="isOpen"
      :title="renamed ? t('vaults.renameOne', { vault: vaultName(renamed) }) : ''"
      :label="t('start.vaultName')"
      :name="renamed?.name ?? ''"
      :working="working"
      :problem="problem"
      @rename="name => $emit('rename', renamed!.number, name)"
    />
  </div>
</template>
