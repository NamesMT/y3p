<script setup lang="ts">
import type { Vaults } from '@local/app/vault/client'
import type { DeviceSettings } from '@local/ui'
import { changesOf, useSaving } from '@local/app/page/settings/change'
import { platform } from '@local/app/platform'
import { useDeviceSettings } from '@local/app/useDeviceSettings'
import { t } from '@local/locales'
import { FillingSettings, SpokenProblem } from '@local/ui'
import { computed, onScopeDispose, ref } from 'vue'
import { isEverywhere } from '../../permissions'
import { setEverywhere } from '../../site-passkeys/arming'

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

/** Passkeys on every website. `null` until it is read */
const everywhere = ref<boolean | null>(null)
const isRequesting = ref(false)
const isPermissionRefused = ref(false)
async function readEverywhere() {
  everywhere.value = await isEverywhere()
}
void readEverywhere()
// The user can also take the access back in the settings of the browser.
const stopWatching = platform.local.watch(() => void readEverywhere())
onScopeDispose(stopWatching)
/** The browser asks only in the click itself, so this waits for nothing before. */
async function changeEverywhere(isWanted: boolean) {
  const changing = setEverywhere(isWanted)
  isPermissionRefused.value = false
  isRequesting.value = true
  try {
    everywhere.value = await changing
    isPermissionRefused.value = isWanted && !everywhere.value
    if (!isWanted)
      vaults.release()
  }
  catch {
    await readEverywhere()
    isPermissionRefused.value = isWanted && !everywhere.value
  }
  finally {
    isRequesting.value = false
  }
}
</script>

<template>
  <SpokenProblem :title="t('settings.notChanged')" :text="isRefused ? t('settings.menuRefused') : problem" />
  <FillingSettings v-model:settings="settings" :has-open-vault="hasOpenVault" :shortcut="shortcut" :everywhere="everywhere" :permission-refused="isPermissionRefused" :requesting="isRequesting" @update:everywhere="changeEverywhere" />
</template>
