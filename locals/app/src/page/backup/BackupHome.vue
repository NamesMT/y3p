<script setup lang="ts">
import type { VaultView } from '@local/ui'
import type { Backup } from '../../useBackup'
import type { Keys } from '../../useKeys'
import type { Vaults } from '../../vault/client'
import { t } from '@local/locales'
import { BackupState, vaultName } from '@local/ui'
import { computed } from 'vue'
import { platform } from '../../platform'

/** The state of the backup of an open vault, in its frame. */
const { vaults, vault } = defineProps<{ backup: Backup, keys: Keys, vaults: Vaults, vault: VaultView }>()

const kit = computed(() => vaults.kit(vault.number).value)
</script>

<template>
  <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-7 pt-4.5">
    <div class="grid mx-auto max-w-150 gap-4">
      <h2 tabindex="-1" class="text-title font-650 leading-tight outline-none focus-visible:shadow-none">
        {{ t('backup.title') }}
      </h2>
      <BackupState
        :vault="vaultName(vault)"
        :backup="vault.backup"
        :kit="kit"
        :is-website="platform.isWebsite"
        @kit="keys.startKit(vault.number)"
        @password="keys.startPassword(vault.number)"
        @export="backup.startExport(vault.number)"
        @restore="backup.open()"
        @copies="backup.showCopies(vault.number)"
      />
    </div>
  </div>
</template>
