<script setup lang="ts">
import type { LockAfter, VaultSettings } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { lockTimes } from '../lock/texts'
import { Button, Field, Notice, Select, Switch } from '../parts'

/** They belong to one vault, and only somebody who can open it can change them. */
defineProps<{
  vault: string
  isOpen: boolean
  /** Whether a fingerprint or the like unlocks it here. Without it, this browser has nothing for that. */
  passkey?: boolean
  /** It can't be turned on. */
  readOnly?: boolean
}>()
defineEmits<{ unlock: [], lockAll: [], passkey: [isOn: boolean] }>()
/** Each change is saved at once: the app gives the settings back when it was. */
const settings = defineModel<VaultSettings>('settings', { required: true })

/** There, nobody hears when the computer locks, and each tab has its own time. */
const isWebsite = computed(() => settings.value.lockWhenHidden !== undefined)

const lockAfter = computed({
  get: () => `${settings.value.lockAfter}` as const,
  set: time => change({
    lockAfter: time === 'everyTime'
      ? time
      : Number(time) as LockAfter,
  }),
})

function change(changes: Partial<VaultSettings>) {
  settings.value = {
    ...settings.value,
    ...changes,
  }
}
</script>

<template>
  <Notice v-if="!isOpen" :title="t('common.lockedVault', { vault })">
    {{ t('settings.lockedAbout') }}
    <template #actions>
      <Button @click="$emit('unlock')">
        {{ t('common.unlock') }}
      </Button>
    </template>
  </Notice>
  <Field
    :label="t('settings.lockAfter')"
    :hint="settings.lockAfter === 'everyTime'
      ? t('settings.lockEveryTime')
      : isWebsite ? t('settings.lockAfterHintWeb') : t('settings.lockAfterHint')"
  >
    <Select v-model="lockAfter" :options="lockTimes()" :disabled="!isOpen" />
  </Field>
  <!-- Turning it on takes more steps, and until then it is off. -->
  <Switch
    v-if="passkey !== undefined"
    :model-value="passkey"
    :label="t('settings.passkey')"
    :hint="isOpen ? t('settings.passkeyHint') : t('settings.passkeyLocked')"
    :disabled="!isOpen || (readOnly && !passkey)"
    @update:model-value="isOn => $emit('passkey', isOn)"
  />
  <Switch
    v-if="isWebsite"
    :model-value="settings.lockWhenHidden!"
    :label="t('settings.lockWhenHidden')"
    :hint="t('settings.lockWhenHiddenHint')"
    :disabled="!isOpen"
    @update:model-value="lockWhenHidden => change({ lockWhenHidden })"
  />
  <Switch
    :model-value="settings.lockWithComputer"
    :label="isWebsite ? t('settings.lockAfterSleep') : t('settings.lockWithComputer')"
    :hint="isWebsite ? t('settings.lockAfterSleepHint') : t('settings.lockWithComputerHint')"
    :disabled="!isOpen"
    @update:model-value="lockWithComputer => change({ lockWithComputer })"
  />
  <Switch
    :model-value="settings.showName"
    :label="t('settings.showName')"
    :hint="t('settings.showNameHint')"
    :disabled="!isOpen"
    @update:model-value="showName => change({ showName })"
  />
  <Button kind="quiet" class="justify-self-start" @click="$emit('lockAll')">
    {{ t('settings.lockAll') }}
  </Button>
</template>
