<script setup lang="ts">
import type { DeviceSettings } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import T from '../lib/T.vue'
import { Field, Select, Switch } from '../parts'

/** Each change is saved at once: the app gives the settings back when it was. */
const { hasOpenVault, shortcut = null, everywhere = null } = defineProps<{
  /** Without one, nobody can change how long copied secrets stay. */
  hasOpenVault: boolean
  /** The keys for filling, as Chrome writes them. Empty if there are none, and `null` before Chrome has said it. */
  shortcut?: string | null
  /** Omitted where the browser does not offer site passkeys. */
  everywhere?: boolean | null
  permissionRefused?: boolean
  requesting?: boolean
}>()
defineEmits<{ 'update:everywhere': [enabled: boolean] }>()
const settings = defineModel<DeviceSettings>('settings', { required: true })

const values = ['15', '30', '60', 'never'] as const
type Time = typeof values[number]
const times = computed(() => values.map(value => ({
  value,
  label: t('settings.clearTime', { time: value }),
})))

const clearAfter = computed({
  get: () => String(settings.value.clearAfter ?? 'never') as Time,
  set: time => change({
    clearAfter: time === 'never'
      ? null
      : Number(time) as 15 | 30 | 60,
  }),
})
const limits = computed(() => t(settings.value.clearAfter === null
  ? 'settings.clearNever'
  : 'settings.clearLimits'))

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
  <div v-if="everywhere !== null">
    <Switch
      :model-value="everywhere"
      :disabled="requesting"
      :label="t('sitePasskeys.everywhere')"
      :hint="t('sitePasskeys.everywhereText')"
      @update:model-value="$emit('update:everywhere', $event)"
    />
    <p role="status" class="pl-12 text-small wrap-anywhere">
      <span v-if="permissionRefused" class="text-warning">{{ t('sitePasskeys.everywhereRefused') }}</span>
      <template v-else-if="everywhere">
        {{ t('sitePasskeys.everywhereReload') }}
      </template>
    </p>
  </div>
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
  <Field :label="t('settings.clearAfter')" :hint="hasOpenVault ? limits : t('settings.hintLocked', { hint: limits })">
    <Select v-model="clearAfter" :options="times" :disabled="!hasOpenVault" />
  </Field>
</template>
