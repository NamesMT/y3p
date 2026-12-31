<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { ListedVault, VaultView } from '../model'
import { t } from '@local/locales'
import { ExternalLink, Lock, ScanLine } from '@lucide/vue'
import { computed } from 'vue'
import { kindsTitle } from '../entry/texts'
import { vaultName } from '../lock/texts'
import VaultState from '../lock/VaultState.vue'
import VaultSwitcher from '../lock/VaultSwitcher.vue'
import { IconButton, Tabs } from '../parts'
import PopupBox from './PopupBox.vue'

/**
 * Around an open vault. The slot has the `EntryList`, and `bottom` what stays in sight below it, such as
 * `RememberSite`.
 */
const { vaults, listed, current } = defineProps<{
  /** All that can be opened, in their order */
  vaults: readonly VaultView[]
  /** For the menu: also those that are still being opened */
  listed?: readonly ListedVault[]
  /** The number of the one that is shown */
  current: number
}>()
defineEmits<{
  switch: [number: number]
  scan: []
  openPage: []
  /** The line about the backup was clicked. */
  backup: []
  /** The line about sync asks for something. */
  sync: []
  lock: []
}>()
const kind = defineModel<EntryType>('kind', { required: true })

const vault = computed(() => vaults.find(({ number }) => number === current)!)
const tabs = computed(() => (['code', 'password', 'token'] as const).map(value => ({
  value,
  label: kindsTitle(value),
})))
</script>

<template>
  <PopupBox>
    <header class="flex items-center gap-1.25 look-compact:gap-2 px-edge pt-2">
      <div class="min-w-0 flex-1">
        <!-- A very long name scrolls. The free edge is for the mark of the focus. -->
        <h1 class="max-h-[4.5em] overflow-y-auto p-1 -m-1 font-650">
          <VaultSwitcher :vaults="listed ?? vaults" :current="current" @switch="$emit('switch', $event)" />
        </h1>
        <VaultState :vault="vault" @sync="$emit('sync')" @backup="$emit('backup')" />
      </div>
      <IconButton v-if="!vault.readOnly" :label="t('popup.scan')" tooltip @click="$emit('scan')">
        <ScanLine />
      </IconButton>
      <IconButton :label="t('popup.fullPage')" tooltip @click="$emit('openPage')">
        <ExternalLink />
      </IconButton>
      <IconButton :label="t('common.lockVault', { vault: vaultName(vault) })" tooltip @click="$emit('lock')">
        <Lock />
      </IconButton>
    </header>
    <Tabs v-model="kind" :label="t('popup.kinds')" :tabs="tabs" class="flex-1">
      <div class="h-full flex flex-col">
        <slot />
        <slot name="bottom" />
      </div>
    </Tabs>
  </PopupBox>
</template>
