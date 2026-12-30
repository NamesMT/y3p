<script setup lang="ts">
import { useField } from '../lib/field'

const model = defineModel<string>({ default: '' })
const field = useField()
</script>

<!-- Chrome can send what it checks the spelling of to Google. -->
<template>
  <input
    v-bind="field"
    v-model="model"
    spellcheck="false"
    autocomplete="off"
    class="block min-h-ctl w-full min-w-0 rounded-ctl border border-input bg-card px-2.5 py-1.5 look-compact:py-0.75 aria-[invalid=true]:(border-2 border-warning) disabled:opacity-50"
  >
</template>
