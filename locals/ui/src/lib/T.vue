<script setup lang="ts" generic="K extends Key">
import type { Key, Values } from '@local/locales'
import type { VNodeChild } from 'vue'
import { piecesOf } from '@local/locales'
import Pieces from './Pieces.vue'

/**
 * A text with tags in it, such as `Press <b>Export</b>`. `<b>` is bold, and any other tag is the slot with its name:
 * `<template #link="{ text }">`. A text without tags is `t(…)`.
 */
defineProps<{ k: K, v?: Values<K> }>()
defineSlots<Record<string, (props: { text: string }) => VNodeChild>>()
</script>

<template>
  <Pieces :pieces="piecesOf(k, v ?? undefined)">
    <template v-for="(_, name) in $slots" :key="name" #[name]="props">
      <slot :name="name" v-bind="props" />
    </template>
  </Pieces>
</template>
