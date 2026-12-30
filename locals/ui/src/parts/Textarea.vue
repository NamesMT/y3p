<script setup lang="ts">
import { useField } from '../lib/field'

const model = defineModel<string>({ default: '' })
const field = useField()
</script>

<!-- See `Input.vue` for the spelling. -->
<template>
  <textarea
    v-bind="field"
    v-model="model"
    spellcheck="false"
    autocomplete="off"
    class="block min-h-16 w-full min-w-0 resize-y rounded-ctl border border-input bg-card px-2.5 py-2 aria-[invalid=true]:(border-2 border-warning) disabled:opacity-50"
  />
</template>
