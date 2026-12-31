<script setup lang="ts">
import { Check } from '@lucide/vue'
import { DropdownMenuItemIndicator, DropdownMenuRadioItem } from 'reka-ui'

defineProps<{ value: string, disabled?: boolean }>()
</script>

<template>
  <DropdownMenuRadioItem
    :value="value"
    :disabled="disabled"
    class="relative pointer-coarse:min-h-11 flex cursor-pointer select-none items-center justify-between gap-3 rounded-item py-2 pl-8 pr-2.5 wrap-anywhere focus:bg-card data-[state=checked]:font-650 focus-visible:-outline-offset-2"
  >
    <DropdownMenuItemIndicator class="absolute left-2.5">
      <Check class="size-4" />
    </DropdownMenuItemIndicator>
    <slot />
  </DropdownMenuRadioItem>
</template>
