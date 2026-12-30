<script setup lang="ts">
import { RadioGroupIndicator, RadioGroupItem } from 'reka-ui'
import Labelled from './Labelled.vue'

/** More about the choice goes in the slot. A click anywhere chooses the card, except on a button in there. */
defineProps<{
  value: string
  label: string
  hint?: string
  /** Without the ground and the edge of a card */
  plain?: boolean
}>()
</script>

<template>
  <div
    class="relative"
    :class="!plain && 'rounded-ctl border-2 border-transparent bg-card p-2.5 has-data-[state=checked]:border-foreground'"
  >
    <Labelled v-slot="{ control }" :label="label" :hint="hint" class="[&>label]:(after:(absolute inset-0 content-empty))">
      <RadioGroupItem
        v-bind="control"
        :value="value"
        class="size-4.5 grid shrink-0 cursor-pointer place-items-center border-2 border-foreground rounded-full"
      >
        <RadioGroupIndicator class="size-2 border border-transparent rounded-full bg-foreground" />
      </RadioGroupItem>
    </Labelled>
    <div v-if="$slots.default" class="pointer-events-none relative mt-1 [&_button]:pointer-events-auto">
      <slot />
    </div>
  </div>
</template>
