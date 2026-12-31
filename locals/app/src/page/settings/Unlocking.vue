<script setup lang="ts">
import type { VaultView } from '@local/ui'
import type { Vaults } from '../../vault/client'
import { t } from '@local/locales'
import { SpokenProblem, UnlockingSettings, vaultName } from '@local/ui'
import { computed } from 'vue'
import { dropPasskey, hasPasskeys } from '../../passkey'
import { changesOf, useSaving } from './change'

const { vaults, vault } = defineProps<{ vaults: Vaults, vault: VaultView }>()
defineEmits<{ unlock: [], lockAll: [], addPasskey: [] }>()

const { problem, save } = useSaving()
const saved = computed(() => vaults.settings(vault.number).value)
const settings = computed({
  get: () => saved.value,
  set: changed => save(() => vaults.changeSettings(vault.number, changesOf(saved.value, changed))),
})

async function removePasskey() {
  const id = await vaults.run(vault.number, 'removePasskey')
  if (id)
    dropPasskey(id)
}
</script>

<template>
  <SpokenProblem :title="t('settings.notChanged')" :text="problem" />
  <UnlockingSettings
    v-model:settings="settings"
    :vault="vaultName(vault)"
    :is-open="vault.open"
    :read-only="vault.readOnly"
    :passkey="hasPasskeys() ? !!vault.hasPasskey : undefined"
    @unlock="$emit('unlock')"
    @lock-all="$emit('lockAll')"
    @passkey="isOn => isOn ? $emit('addPasskey') : save(removePasskey)"
  />
</template>
