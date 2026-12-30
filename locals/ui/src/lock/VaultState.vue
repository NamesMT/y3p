<script setup lang="ts">
import type { VaultView } from '../model'
import { computed } from 'vue'
import { backupText } from '../backup/texts'
import SyncLine from '../sync/SyncLine.vue'

/** Under the name of an open vault, where there is little room: its sync, and its backup only if that needs something. */
const { vault, saysBackup } = defineProps<{
  vault: VaultView
  /** Something else on the page already says that there is no backup. */
  saysBackup?: boolean
}>()
defineEmits<{ sync: [], backup: [] }>()

const backup = computed(() => saysBackup || ['fine', 'synced'].includes(vault.backup.state)
  ? null
  : backupText(vault.backup))
</script>

<template>
  <SyncLine v-if="vault.sync" :sync="vault.sync" @open="$emit('sync')" />
  <button
    v-if="backup"
    type="button"
    class="block min-h-6 cursor-pointer rounded-sm text-left text-small text-warning font-650 underline-offset-3 hover:underline"
    @click="$emit('backup')"
  >
    {{ backup }}
  </button>
</template>
