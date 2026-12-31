<script setup lang="ts">
import type { Vaults } from '@local/app/vault/client'
import { platform } from '@local/app/platform'
import { SitePasskeysSwitch } from '@local/ui'
import { onScopeDispose, ref } from 'vue'
import { isEverywhere } from '../../permissions'
import { setEverywhere } from '../../site-passkeys/arming'

const { vaults } = defineProps<{ vaults: Vaults }>()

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
</template>
