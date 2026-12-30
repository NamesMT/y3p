<script setup lang="ts">
import { useTemplateRef } from 'vue'
import { Button } from '../parts'

/** A button that lets the user choose a file. */
defineProps<{
  /** What the window for choosing shows at first. The user can take any other file, so it must be checked. */
  accept?: string
  kind?: 'main' | 'quiet'
  loading?: boolean
}>()
const emit = defineEmits<{ file: [file: File] }>()

const input = useTemplateRef('input')
function take() {
  const [file] = input.value!.files!
  // Otherwise the same file, after a repair, would be no change.
  input.value!.value = ''
  if (file)
    emit('file', file)
}
</script>

<template>
  <div>
    <Button :kind="kind" :loading="loading" @click="input!.click()">
      <slot />
    </Button>
    <input ref="input" type="file" :accept="accept" class="hidden" @change="take">
  </div>
</template>
