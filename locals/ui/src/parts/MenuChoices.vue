<script setup lang="ts" generic="T extends string">
import { DropdownMenuRadioGroup } from 'reka-ui'

/** One of several `MenuChoice`s in a menu. */
defineProps<{ label: string }>()
const model = defineModel<T>()
</script>

<template>
  <DropdownMenuRadioGroup v-model="model" :aria-label="label">
    <slot />
  </DropdownMenuRadioGroup>
</template>
