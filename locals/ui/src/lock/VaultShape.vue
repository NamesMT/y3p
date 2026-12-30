<script setup lang="ts">
import { Circle, Diamond, Hexagon, Pentagon, Square, Triangle } from '@lucide/vue'

/** So that locked vaults can be told apart at a glance. The number stands beside it. */
defineProps<{ number: number }>()

const shapes = [
  Circle,
  Diamond,
  Square,
  Triangle,
  Hexagon,
  Pentagon,
]
</script>

<template>
  <component :is="shapes[(number - 1) % shapes.length]" />
</template>
