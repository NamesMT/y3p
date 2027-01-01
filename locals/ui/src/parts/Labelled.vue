<script setup lang="ts">
import { Label } from 'reka-ui'
import { computed, useId } from 'vue'

/** A small control with its label and hint beside it. All of them can be clicked. */
const { label, hint, spoken } = defineProps<{
  label: string
  hint?: string
  /** For screen readers, where the label alone doesn't say what it is about */
  spoken?: string
}>()

const id = useId()
const control = computed(() => ({
  'id': id,
  ...spoken
    ? { 'aria-label': spoken }
    : { 'aria-labelledby': `${id}-label` },
  'aria-describedby': hint
    ? `${id}-hint`
    : undefined,
}))
</script>

<template>
  <div class="flex items-start">
    <slot :control="control" />
    <Label :for="id" class="min-w-0 flex-1 cursor-pointer pl-2.5 wrap-anywhere">
      <span :id="`${id}-label`" class="block font-semibold">{{ label }}</span>
      <span v-if="hint" :id="`${id}-hint`" class="block whitespace-pre-line text-small text-muted-foreground">{{ hint }}</span>
    </Label>
  </div>
</template>
