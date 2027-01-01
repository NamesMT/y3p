<script setup lang="ts">
import type { VaultView } from '@local/ui'
import type { Component } from 'vue'
import type { Backup } from '../../useBackup'
import type { Keys } from '../../useKeys'
import type { Sync } from '../../useSync'
import type { Vaults } from '../../vault/client'
import type { WebNotices } from '../web'
import type { SettingsSection } from './section'
import { t } from '@local/locales'
import { BackupState, ManageVaults, MovingSettings, Settings, SyncSettings, toast, vaultName } from '@local/ui'
import { computed, ref } from 'vue'
import { platform } from '../../platform'
import { codeOf } from '../../vault/protocol'
import { vaultText } from '../../vaults/texts'
import Advanced from './Advanced.vue'
import Look from './Look.vue'
import Unlocking from './Unlocking.vue'

/** The settings beside the left column. They also open while the vault is locked. */
const { vaults, vault, backup } = defineProps<{ vaults: Vaults, vault: VaultView, backup: Backup, keys: Keys, sync: Sync, filling?: Component, web?: WebNotices }>()
const emit = defineEmits<{ unlock: [], import: [] }>()

const section = defineModel<SettingsSection>('section', { required: true })
const views = computed(() => vaults.views.value)
/** By their ids */
const entryNames = computed(() => Object.fromEntries(vaults.entries(vault.number).value.map(({ id, name }) => [id, name])))
const kit = computed(() => vaults.kit(vault.number).value)

/** Also those that look locked here: one can be open in another page alone. */
async function lockAll() {
  await vaults.lockAll().catch(() => toast(t('page.lockedHere')))
}

const renaming = ref(false)
const renameProblem = ref<string>()
async function rename(what: 'renameVault' | 'renameDevice', number: number, name: string) {
  renaming.value = true
  renameProblem.value = undefined
  try {
    await vaults.run(number, what, name)
    toast(t('settings.nameSaved'))
  }
  catch (error) {
    renameProblem.value = vaultText(codeOf(error))
  }
  renaming.value = false
}

/** A locked vault opens first, and then the state of its backup is shown. */
function whenOpen(run: () => void): void {
  if (vault.open)
    return run()
  emit('unlock')
  backup.showHome()
}
</script>

<template>
  <Settings v-model:section="section" :vault="vaultName(vault)" :fills="!!filling">
    <Look v-if="section === 'look'" :vaults="vaults" :web="web" />
    <component :is="filling" v-else-if="section === 'filling'" :vaults="vaults" />
    <Advanced v-else-if="section === 'advanced'" :vaults="vaults" :fills="!!filling" />
    <ManageVaults
      v-else-if="section === 'vaults'"
      :vaults="views"
      :removed="views.filter(({ removed }) => removed).length"
      :working="renaming"
      :problem="renameProblem"
      @create="keys.startCreating('other')"
      @restore="backup.open()"
      @rename="(number, name) => rename('renameVault', number, name)"
      @join="sync.startJoin"
      @remove="number => keys.startRemoving(number)"
      @show-removed="keys.showRemoved"
    />
    <Unlocking v-else-if="section === 'unlocking'" :key="vault.number" :vaults="vaults" :vault="vault" @unlock="$emit('unlock')" @lock-all="lockAll" @add-passkey="keys.startPasskey(vault.number)" />
    <SyncSettings
      v-else-if="section === 'sync'"
      :vault="vaultName(vault)"
      :open="vault.open"
      :read-only="vault.readOnly"
      :sync="vault.sync ?? null"
      :entries="entryNames"
      :working="sync.working.value"
      :renaming="renaming"
      :problem="renameProblem"
      @rename="name => rename('renameDevice', vault.number, name)"
      @unlock="$emit('unlock')"
      @connect="sync.startConnect(vault.number)"
      @now="vaults.syncNow(vault.number).catch(() => {})"
      @add-device="sync.addDevice(vault.number)"
      @confirm="sync.askAccess(vault.number)"
      @review="sync.review(vault.number)"
      @allow="sync.allow(vault.number)"
      @sign-in="sync.signInAgain(vault.number)"
      @join="sync.startJoin"
      @manage="section = 'vaults'"
      @dismiss="type => vaults.dismissNote(vault.number, type)"
      @stop="sync.startStop(vault.number)"
      @devices="sync.showDevices(vault.number)"
      @trust="ids => sync.trust(vault.number, ids)"
      @move="isFollowing => sync.startMove(vault.number, isFollowing)"
      @update-codes="sync.showUpdates(vault.number)"
      @leave-old="files => sync.leaveOld(vault.number, files)"
    />
    <BackupState
      v-else-if="section === 'backup'"
      :vault="vaultName(vault)"
      :backup="vault.open ? vault.backup : null"
      :kit="kit"
      :is-website="platform.isWebsite"
      @unlock="whenOpen(() => {})"
      @kit="whenOpen(() => keys.startKit(vault.number))"
      @export="whenOpen(() => backup.startExport(vault.number))"
      @password="whenOpen(() => keys.startPassword(vault.number))"
      @restore="backup.open()"
      @copies="whenOpen(() => backup.showCopies(vault.number))"
    />
    <MovingSettings v-else :vault="vaultName(vault)" :read-only="vault.open && vault.readOnly" @import="$emit('import')" @export="whenOpen(() => backup.startExport(vault.number))" @plain="whenOpen(() => backup.startPlain(vault.number))" />
  </Settings>
</template>
