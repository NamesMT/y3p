<script setup lang="ts">
import { useEarly } from '../lib/early'
import Tooltip from './Tooltip.vue'

defineOptions({ inheritAttrs: false })
const { label, tooltip = false } = defineProps<{
  label: string
  /** Shows the label beside the mouse or the focus. Not in the rows of a list, where it costs too much. */
  tooltip?: boolean
}>()
const early = useEarly()
</script>

<template>
  <Tooltip :text="label" :disabled="!tooltip" is-label>
    <button
      v-bind="early ? { ...$attrs, 'aria-disabled': true } : $attrs"
      type="button"
      :aria-label="label"
      class="grid size-ctl look-compact:size-6.5 pointer-coarse:size-ctl! shrink-0 cursor-pointer place-items-center rounded-ctl hover:bg-card disabled:(cursor-default opacity-50) aria-disabled:(cursor-default opacity-50) [&_svg]:size-5"
    >
      <slot />
    </button>
  </Tooltip>
</template>
