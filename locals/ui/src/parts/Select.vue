<script setup lang="ts" generic="T extends string">
import { Check, ChevronDown } from '@lucide/vue'
import {
  SelectContent,
  SelectIcon,
  SelectItem,
  SelectItemIndicator,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectValue,
} from 'reka-ui'
import { useField } from '../lib/field'

defineOptions({ inheritAttrs: false })
const { options } = defineProps<{
  /** No value is empty: Reka UI keeps that for "nothing chosen". */
  options: readonly { value: T, label: string, disabled?: boolean }[]
  disabled?: boolean
}>()
const model = defineModel<T>()
const field = useField()
</script>

<!-- Without Reka's `SelectViewport`: it writes a `<style>`, which the policy refuses. The list scrolls by itself. -->
<template>
  <SelectRoot v-model="model" :disabled="disabled">
    <SelectTrigger
      v-bind="{ ...field, ...$attrs }"
      class="min-h-ctl w-full flex cursor-pointer items-center justify-between gap-2 border border-input rounded-ctl bg-card px-2.5 py-1.5 look-compact:py-0.75 text-left aria-[invalid=true]:(border-2 border-warning) disabled:opacity-50"
    >
      <SelectValue class="min-w-0 wrap-anywhere">
        {{ options.find(({ value }) => value === model)?.label }}
      </SelectValue>
      <SelectIcon as-child>
        <ChevronDown class="size-4 shrink-0" />
      </SelectIcon>
    </SelectTrigger>
    <SelectPortal>
      <SelectContent
        position="popper"
        :side-offset="4"
        class="z-50 max-h-[var(--reka-select-content-available-height)] max-w-[calc(100vw-20px)] min-w-[var(--reka-select-trigger-width)] overflow-y-auto border border-input rounded-ctl bg-background p-1.25 shadow-float"
      >
        <SelectItem
          v-for="{ value, label, disabled: isDisabled } in options"
          :key="value"
          :value="value"
          :disabled="isDisabled"
          class="pointer-coarse:min-h-11 flex shrink-0 cursor-pointer select-none items-center justify-between gap-3 rounded-item px-2.5 py-2 focus:bg-card data-[disabled]:(pointer-events-none opacity-50) focus-visible:-outline-offset-2"
        >
          <SelectItemText class="min-w-0 wrap-anywhere">
            {{ label }}
          </SelectItemText>
          <SelectItemIndicator class="shrink-0">
            <Check class="size-4" />
          </SelectItemIndicator>
        </SelectItem>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>
