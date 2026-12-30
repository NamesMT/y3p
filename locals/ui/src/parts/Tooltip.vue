<script setup lang="ts">
import { TooltipContent, TooltipPortal, TooltipRoot, TooltipTrigger } from 'reka-ui'

// Around one button. The provider is in `PageParts`.
defineProps<{
  text: string
  disabled?: boolean
  /** The text is already the name of the button, so it is not spoken again. */
  isLabel?: boolean
}>()
</script>

<template>
  <slot v-if="disabled" />
  <TooltipRoot v-else>
    <TooltipTrigger as-child v-bind="isLabel ? { 'aria-describedby': undefined } : {}">
      <slot />
    </TooltipTrigger>
    <TooltipPortal>
      <TooltipContent
        data-tooltip
        :side-offset="4"
        :collision-padding="8"
        class="z-50 max-w-60 animate-show rounded-sm border border-transparent bg-foreground px-2.5 py-1.5 text-small text-background wrap-anywhere"
      >
        {{ text }}
      </TooltipContent>
    </TooltipPortal>
  </TooltipRoot>
</template>
