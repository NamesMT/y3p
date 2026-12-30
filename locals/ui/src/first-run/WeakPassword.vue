<script setup lang="ts">
import { t } from '@local/locales'
import { onMounted, useId } from 'vue'
import { speak } from '../lib/speak'
import { Button, Notice } from '../parts'

/** Asks before a weak password is used. The focus starts on the safe answer. */
defineEmits<{ change: [], use: [] }>()

const id = useId()
onMounted(() => {
  speak(`${t('start.weak')} ${t('start.weakAbout')}`)
  document.getElementById(id)?.focus()
})
</script>

<template>
  <Notice warning :title="t('start.weak')">
    {{ t('start.weakAbout') }}
    <template #actions>
      <Button :id="id" @click="$emit('change')">
        {{ t('start.chooseLonger') }}
      </Button>
      <Button kind="quiet" @click="$emit('use')">
        {{ t('start.useAnyway') }}
      </Button>
    </template>
  </Notice>
</template>
