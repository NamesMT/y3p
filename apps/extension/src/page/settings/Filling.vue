<script setup lang="ts">
import type { Vaults } from '@local/app/vault/client'
import type { DeviceSettings } from '@local/ui'
import { changesOf, useSaving } from '@local/app/page/settings/change'
import { useDeviceSettings } from '@local/app/useDeviceSettings'
import { t } from '@local/locales'
import { FillingSettings, SpokenProblem } from '@local/ui'
import { computed, ref } from 'vue'
import Everywhere from './Everywhere.vue'

const { vaults } = defineProps<{ vaults: Vaults }>()

const { problem, save } = useSaving()
const isRefused = ref(false)
const saved = useDeviceSettings()
const settings = computed({
  get: () => saved.value,
  set: changed => save(() => change(changesOf(saved.value, changed))),
})
const shortcut = ref<string | null>(null)
chrome.commands.getAll().then(all => shortcut.value = all.find(({ name }) => name === 'fill')?.shortcut ?? null, () => {})
const hasOpenVault = computed(() => vaults.views.value.some(({ open }) => open))

/**
 * Chrome takes the question for the permission only in the click itself, so nothing may be waited for before it.
 * In Firefox, y3p always has it.
 */
async function change(changes: Partial<DeviceSettings>) {
  isRefused.value = false
  const menu = {
    permissions: ['contextMenus' as const],
  }
  if (!import.meta.env.FIREFOX && changes.fillFromMenu && !await chrome.permissions.request(menu)) {
    isRefused.value = true
    return
  }
  await vaults.changeDeviceSettings(changes)
  // The item goes with it. What stays of a permission that Chrome keeps does nothing.
  if (!import.meta.env.FIREFOX && changes.fillFromMenu === false)
    await chrome.permissions.remove(menu).catch(() => {})
}
</script>

<template>
  <SpokenProblem :title="t('settings.notChanged')" :text="isRefused ? t('settings.menuRefused') : problem" />
  <FillingSettings v-model:settings="settings" :has-open-vault="hasOpenVault" :shortcut="shortcut">
    <Everywhere :vaults="vaults" />
  </FillingSettings>
</template>
