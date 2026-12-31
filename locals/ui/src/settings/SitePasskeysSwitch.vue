<script setup lang="ts">
import { t } from '@local/locales'
import { Switch } from '../parts'

defineProps<{
  everywhere: boolean
  permissionRefused?: boolean
  requesting?: boolean
}>()
defineEmits<{ 'update:everywhere': [enabled: boolean] }>()
</script>

<template>
  <div>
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
</template>
