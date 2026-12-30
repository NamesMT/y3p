<script setup lang="ts">
import type { DraftView } from '@local/ui'
import { DraftFound } from '@local/ui'

// A file of its own, so that the popup can load only this part later.
defineProps<{ drafts: DraftView[] }>()
defineEmits<{ open: [id: string], discard: [id: string] }>()
</script>

<template>
  <DraftFound :drafts="drafts" @open="id => $emit('open', id)" @discard="id => $emit('discard', id)" />
</template>
