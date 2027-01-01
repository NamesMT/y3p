<script setup lang="ts">
import type { FieldAttributes } from '../lib/field'
import { Label } from 'reka-ui'
import { computed, provide, useId, watch } from 'vue'
import { fieldKey } from '../lib/field'
import { speak } from '../lib/speak'

/** A label, one control of this folder, and what is said about it. The control gets its id from here. */
const { label, id = useId(), hint, error, required } = defineProps<{
  label: string
  id?: string
  hint?: string
  error?: string
  /** Marked, in a form where other fields can stay empty. The form checks it itself. */
  required?: boolean
}>()

provide(fieldKey, computed<FieldAttributes>(() => ({
  'id': id,
  'aria-labelledby': `${id}-label`,
  'aria-describedby': [error && `${id}-error`, hint && `${id}-hint`].filter(Boolean).join(' ') || undefined,
  'aria-invalid': error ? true : undefined,
  'aria-required': required ? true : undefined,
})))

watch(() => error, (text) => {
  if (text)
    speak(text)
})
</script>

<template>
  <div class="min-w-0">
    <div class="mb-1.25 hyphens-auto font-semibold wrap-break-word">
      <Label :id="`${id}-label`" :for="id">{{ label }}</Label><span v-if="required" aria-hidden="true" class="text-[light-dark(#b3261e,#ff9a92)]"> *</span>
    </div>
    <slot />
    <p v-if="error" :id="`${id}-error`" class="mt-1.25 text-small text-warning font-semibold wrap-anywhere">
      {{ error }}
    </p>
    <p v-if="hint" :id="`${id}-hint`" class="mt-1.25 hyphens-auto text-small text-muted-foreground wrap-break-word">
      {{ hint }}
    </p>
  </div>
</template>
