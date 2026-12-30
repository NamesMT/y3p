<script setup lang="ts">
import { SliderRange, SliderRoot, SliderThumb, SliderTrack } from 'reka-ui'
import { computed } from 'vue'
import { useField } from '../lib/field'

defineOptions({ inheritAttrs: false })
/** In a `Field`, or with an `aria-label`. `aria-valuetext` can say more than the number. */
const { min = 0, max = 100, step = 1, track } = defineProps<{
  min?: number
  max?: number
  step?: number
  /** Shows what is chosen: a hue from 0 to 360, or how strong the colours are. */
  track?: 'hues' | 'strength'
}>()
const model = defineModel<number>({ required: true })
const values = computed({
  get: () => [model.value],
  set: ([value]) => {
    model.value = value!
  },
})
const field = useField()

const tracks = {
  hues: 'bg-[linear-gradient(90deg_in_oklch_longer_hue,oklch(0.72_0.13_0),oklch(0.72_0.13_360))]',
  strength: 'bg-[linear-gradient(90deg,var(--background),var(--primary))]',
}
</script>

<template>
  <SliderRoot
    v-model="values"
    :min="min"
    :max="max"
    :step="step"
    class="relative h-6 w-full flex cursor-pointer touch-none select-none items-center"
    :class="$attrs.class"
  >
    <SliderTrack class="relative h-3.5 w-full overflow-hidden border border-input rounded-full bg-card" :class="track && tracks[track]">
      <SliderRange v-if="!track" class="absolute h-full bg-muted-foreground" />
    </SliderTrack>
    <SliderThumb
      v-bind="{ ...field, ...$attrs, class: undefined }"
      class="block size-6 border border-foreground rounded-full bg-foreground shadow-[inset_0_0_0_3px_var(--background)] focus-visible:shadow-[0_0_0_2px_var(--background),inset_0_0_0_3px_var(--background)]"
    />
  </SliderRoot>
</template>
