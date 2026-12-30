<script setup lang="ts">
import { DropdownMenuItem } from 'reka-ui'

defineProps<{ disabled?: boolean }>()
defineEmits<{ select: [] }>()
</script>

<template>
  <DropdownMenuItem
    :disabled="disabled"
    class="pointer-coarse:min-h-11 flex cursor-pointer select-none items-center gap-2 rounded-item px-2.5 py-2 wrap-anywhere focus:bg-card data-[disabled]:(pointer-events-none opacity-50) focus-visible:-outline-offset-2 [&>svg]:(size-4 shrink-0)"
    @select="$emit('select')"
  >
    <slot />
  </DropdownMenuItem>
</template>
