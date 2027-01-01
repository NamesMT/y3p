<script setup lang="ts">
import type { Shown } from '../model'
import { t } from '@local/locales'
import { computed, onBeforeUnmount, watch } from 'vue'
import { waits } from '../lib/waits'
import LockedValue from '../locked/LockedValue.vue'
import { Button } from '../parts'

/** A secret that is fetched only when the user asks for it, and goes away again after a while. */
const { shown } = defineProps<{ name: string, shown?: Shown, locked?: boolean }>()
const emit = defineEmits<{ show: [], hide: [] }>()

const value = computed(() => {
  if (!shown)
    return ''
  if ('code' in shown)
    return shown.code
  const { text, otp } = shown
  return otp
    ? [
        text,
        otp.algorithm.toUpperCase(),
        t('field.digits', { number: otp.digits }),
        t('field.seconds', { number: otp.period }),
      ].join(' · ')
    : text
})

let timer: ReturnType<typeof setTimeout> | undefined
watch(() => !!shown, (isShown) => {
  clearTimeout(timer)
  if (isShown)
    timer = setTimeout(emit, waits.shown, 'hide')
}, { immediate: true })
// Also when the choice around it goes away, so that the app drops the secret.
onBeforeUnmount(() => {
  clearTimeout(timer)
  if (shown)
    emit('hide')
})
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-2.5">
    <span v-if="shown" class="min-w-0 whitespace-pre-wrap wrap-anywhere">{{ value || t('field.empty') }}</span>
    <LockedValue v-else-if="locked" />
    <span v-else aria-hidden="true">••••••••</span>
    <Button kind="link" :aria-label="t(shown ? 'compare.hideOne' : 'compare.showOne', { name })" @click="shown ? $emit('hide') : $emit('show')">
      {{ shown ? t('common.hide') : t('common.show') }}
    </Button>
  </div>
</template>
