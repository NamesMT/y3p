<script setup lang="ts">
import type { Vaults } from '../../vault/client'
import { t } from '@local/locales'
import { AdvancedSettings, SpokenProblem } from '@local/ui'
import { computed } from 'vue'
import { platform } from '../../platform'
import { useDeviceSettings } from '../../useDeviceSettings'
import { changesOf, useSaving } from './change'

const { vaults } = defineProps<{ vaults: Vaults, fills: boolean }>()

const { problem, save } = useSaving()
const saved = useDeviceSettings()
const settings = computed({
  get: () => saved.value,
  set: changed => save(() => vaults.changeDeviceSettings(changesOf(saved.value, changed))),
})
const hasOpenVault = computed(() => vaults.views.value.some(({ open }) => open))
</script>

<template>
  <SpokenProblem :title="t('settings.notChanged')" :text="problem" />
  <AdvancedSettings v-model:settings="settings" :has-open-vault="hasOpenVault" :fills="fills" :has-passkeys="platform.canUsePasskeys" />
</template>
