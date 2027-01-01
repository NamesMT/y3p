<script setup lang="ts">
import type { DeviceSettings } from '../model'
import { t } from '@local/locales'
import T from '../lib/T.vue'
import { Switch } from '../parts'
import ClearAfter from './ClearAfter.vue'

/** Each change is saved at once: the app gives the settings back when it was. */
const { hasOpenVault, shortcut = null } = defineProps<{
  /** Without one, nobody can change how long copied secrets stay. */
  hasOpenVault: boolean
  /** The keys for filling, as Chrome writes them. Empty if there are none, and `null` before Chrome has said it. */
  shortcut?: string | null
}>()
const settings = defineModel<DeviceSettings>('settings', { required: true })

/** Pages of Chrome cannot be linked to. */
const SHORTCUTS = 'chrome://extensions/shortcuts'

function change(changes: Partial<DeviceSettings>) {
  settings.value = {
    ...settings.value,
    ...changes,
  }
}
</script>

<template>
  <Switch
    :model-value="settings.rememberWebsites"
    :label="t('settings.rememberWebsites')"
    :hint="t('settings.rememberWebsitesHint')"
    @update:model-value="rememberWebsites => change({ rememberWebsites })"
  />
  <Switch
    :model-value="settings.fillFromMenu"
    :label="t('settings.fillFromMenu')"
    :hint="t('settings.fillFromMenuHint')"
    @update:model-value="fillFromMenu => change({ fillFromMenu })"
  />
  <slot />
  <div v-if="shortcut !== null">
    <p class="font-650">
      {{ t('settings.shortcut') }}
    </p>
    <p class="text-small text-muted-foreground wrap-anywhere">
      <T :k="shortcut ? 'settings.shortcutAbout' : 'settings.shortcutNone'" :v="{ keys: shortcut, address: SHORTCUTS }">
        <template #address="{ text }">
          <span class="select-all">{{ text }}</span>
        </template>
      </T>
    </p>
  </div>
  <ClearAfter :model-value="settings.clearAfter" :has-open-vault="hasOpenVault" @update:model-value="clearAfter => change({ clearAfter })" />
</template>
