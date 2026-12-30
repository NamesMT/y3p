<script setup lang="ts">
import type { EntryView } from '../model'
import { computed } from 'vue'
import { tileColours } from './colour'
import { firstCharacter, symbols } from './symbols'

/** The icon of an entry: a built-in symbol, a letter or an emoji. Without one, the first letter of the name. */
const { entry } = defineProps<{ entry: Pick<EntryView, 'name' | 'icon' | 'hue'> }>()

const symbol = computed(() => entry.icon !== null && Object.hasOwn(symbols, entry.icon)
  ? symbols[entry.icon]!.picture
  : null)
/** A longer text is a symbol that only a later version knows. An empty one is allowed too. */
const letter = computed(() => entry.icon && firstCharacter(entry.icon) === entry.icon
  ? entry.icon
  : firstCharacter(entry.name).toUpperCase() || '?')
</script>

<!-- The letter grows with the tile, not with the text. -->
<template>
  <span
    class="size-tile grid shrink-0 place-items-center overflow-hidden rounded-[30%] text-[calc(var(--tile)*0.45)] look-compact:text-[calc(var(--tile)*0.6)] font-bold leading-none [&>svg]:size-[62%] look-compact:[&>svg]:(size-[74%] stroke-[2.5])"
    :style="tileColours(entry.hue)"
    aria-hidden="true"
  >
    <component :is="symbol" v-if="symbol" />
    <template v-else>{{ letter }}</template>
  </span>
</template>
