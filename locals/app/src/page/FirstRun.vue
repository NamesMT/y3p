<script setup lang="ts">
import type { Installation } from '@local/ui'
import { Welcome } from '@local/ui'
import { computed } from 'vue'
import { useLook } from '../useLook'

/** While there is no vault to show */
defineProps<{ removed: number, installation?: Installation }>()
defineEmits<{ create: [], restore: [], join: [], showRemoved: [], install: [], home: [] }>()

const { choice, change } = useLook()
const look = computed({
  get: () => choice.value.look,
  set: look => change({ look }),
})
</script>

<template>
  <Welcome v-model:look="look" :mode="choice.mode" :removed="removed" :installation="installation" @create="$emit('create')" @restore="$emit('restore')" @join="$emit('join')" @show-removed="$emit('showRemoved')" @install="$emit('install')" @home="$emit('home')">
    <slot />
  </Welcome>
</template>
