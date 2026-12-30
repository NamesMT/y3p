<script setup lang="ts">
import type { Piece } from '@local/locales'
import type { VNodeChild } from 'vue'

/** Only for `T.vue`. */
defineProps<{ pieces: Piece[] }>()
defineSlots<Record<string, (props: { text: string }) => VNodeChild>>()

function textOf(pieces: Piece[]): string {
  return pieces.map(piece => typeof piece === 'string'
    ? piece
    : textOf(piece.pieces)).join('')
}
</script>

<template>
  <template v-for="(piece, index) in pieces" :key="index">
    <template v-if="typeof piece === 'string'">
      {{ piece }}
    </template><b v-else-if="piece.tag === 'b'" class="font-650">{{ textOf(piece.pieces) }}</b><slot v-else :name="piece.tag" :text="textOf(piece.pieces)" />
  </template>
</template>
