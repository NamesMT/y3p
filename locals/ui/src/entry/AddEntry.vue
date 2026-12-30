<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import { t } from '@local/locales'
import { Plus, ScanLine } from '@lucide/vue'
import { IconButton } from '../parts'

/** For the slot `beside` of the list. */
defineProps<{
  kind: EntryType
  /** Offers the camera too. */
  scans?: boolean
}>()
defineEmits<{ add: [], scan: [] }>()
</script>

<template>
  <IconButton v-if="scans && kind === 'code'" :label="t('import.codes')" @click="$emit('scan')">
    <ScanLine />
  </IconButton>
  <IconButton :label="t('entry.add', { kind })" tooltip @click="$emit('add')">
    <Plus />
  </IconButton>
</template>
