<script setup lang="ts" generic="T extends string">
import { RadioGroupRoot } from 'reka-ui'

/** A choice between `RadioCard`s. The class places them. */
defineProps<{ label: string }>()
const model = defineModel<T>()
</script>

<template>
  <RadioGroupRoot v-model="model" :aria-label="label">
    <slot />
  </RadioGroupRoot>
</template>
