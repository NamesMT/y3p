<script setup lang="ts">
import type { Vaults } from '@local/app/vault/client'
import { platform } from '@local/app/platform'
import { t } from '@local/locales'
import { SitePasskeysSwitch, SpokenProblem, Switch } from '@local/ui'
import { onScopeDispose, ref } from 'vue'
import { isEverywhere } from '../../permissions'
import { quickEnabled, setEverywhere, setQuick, setSavesLogins, wouldSaveLogins } from '../../site-passkeys/arming'

const { vaults } = defineProps<{ vaults: Vaults }>()

/** Passkeys on every website. `null` until it is read */
const everywhere = ref<boolean | null>(null)
const isRequesting = ref(false)
const isPermissionRefused = ref(false)
const quick = ref(true)
const saves = ref(true)
const failed = ref(false)
async function change(set: (enabled: boolean) => Promise<void>, enabled: boolean) {
  isRequesting.value = true
  failed.value = false
  try {
    await set(enabled)
    await readEverywhere()
  }
  catch {
    failed.value = true
  }
  finally {
    isRequesting.value = false
  }
}
async function readEverywhere() {
  quick.value = await quickEnabled()
  saves.value = await wouldSaveLogins()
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
  }
  catch {
    await readEverywhere()
    isPermissionRefused.value = isWanted && !everywhere.value
  }
  finally {
    if (everywhere.value === false)
      vaults.release()
    isRequesting.value = false
  }
}
</script>

<template>
  <SitePasskeysSwitch v-if="everywhere !== null" :everywhere="everywhere" :permission-refused="isPermissionRefused" :requesting="isRequesting" @update:everywhere="changeEverywhere" />
  <div v-if="everywhere !== null" class="grid mt-3 gap-3">
    <Switch :model-value="quick" :disabled="isRequesting" :label="t('sitePasskeys.quickField')" :hint="t('sitePasskeys.quickHint')" @update:model-value="enabled => change(setQuick, enabled)" />
    <Switch :model-value="saves" :disabled="isRequesting" :label="t('sitePasskeys.saveLogins')" :hint="t('sitePasskeys.saveLoginsHint')" @update:model-value="enabled => change(setSavesLogins, enabled)" />
    <SpokenProblem v-if="failed" :title="t('settings.notChanged')" :text="t('common.somethingWrong')" />
  </div>
</template>
