<script setup lang="ts">
import { Check } from '@lucide/vue'
import { CheckboxIndicator, CheckboxRoot } from 'reka-ui'
import Labelled from './Labelled.vue'

defineProps<{ label: string, hint?: string, spoken?: string, disabled?: boolean }>()
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <Labelled v-slot="{ control }" :label="label" :hint="hint" :spoken="spoken">
    <CheckboxRoot
      v-bind="control"
      v-model="model"
      :disabled="disabled"
      class="size-4.5 grid shrink-0 cursor-pointer place-items-center border-2 border-foreground rounded-[4px] disabled:opacity-50 data-[state=checked]:(bg-foreground text-background)"
    >
      <CheckboxIndicator>
        <Check class="size-3.5 stroke-3" />
      </CheckboxIndicator>
    </CheckboxRoot>
  </Labelled>
</template>
