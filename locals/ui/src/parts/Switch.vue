<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from 'reka-ui'
import Labelled from './Labelled.vue'

/** For a setting that holds at once. In a form, use a `Checkbox`. */
defineProps<{ label: string, hint?: string, disabled?: boolean }>()
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <Labelled v-slot="{ control }" :label="label" :hint="hint">
    <SwitchRoot
      v-bind="control"
      v-model="model"
      :disabled="disabled"
      class="h-5.5 w-9.5 flex shrink-0 cursor-pointer items-center rounded-full border border-input bg-card px-0.75 disabled:opacity-50 data-[state=checked]:(border-foreground bg-foreground)"
    >
      <SwitchThumb class="size-3.5 border border-transparent rounded-full bg-muted-foreground transition-transform data-[state=checked]:(translate-x-4 bg-background)" />
    </SwitchRoot>
  </Labelled>
</template>
