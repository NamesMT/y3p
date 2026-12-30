<script setup lang="ts">
import { onMounted, useTemplateRef, watch } from 'vue'

/**
 * A page with one thing to do, in the full page and in the popup. When it appears, or shows something else under
 * another title, the focus goes to the title: so a screen reader reads on from there, and Tab goes to the first
 * control.
 */
const { title, counts } = defineProps<{
  title: string
  /**
   * At the top, beside the name of the app. Without it, this is a part of a `PopupBox`, which is the `<main>` of the
   * popup.
   */
  context?: string
  /**
   * The title is a number that goes on while the user does something else here. Then it takes the focus only if the
   * control that had it is gone, and whoever sets this speaks the number.
   */
  counts?: boolean
  /** For a picture */
  wide?: boolean
}>()

const heading = useTemplateRef('heading')
const focus = () => heading.value?.focus()
onMounted(focus)
watch(() => title, () => {
  if (!counts || document.activeElement === document.body)
    focus()
}, { flush: 'post' })
/** For a screen that loses the control with the focus */
defineExpose({ focus })
</script>

<template>
  <component
    :is="context ? 'main' : 'section'"
    class="mx-auto grid w-full grid-cols-1 content-start gap-4 px-edge pb-9 pt-7 wrap-anywhere max-sm:pt-[calc(18px+env(safe-area-inset-top))]"
    :class="[wide ? 'max-w-250' : 'max-w-[calc(572px+var(--edge)*2)]', !context && 'min-h-0 flex-1 overflow-y-auto']"
  >
    <header v-if="context" class="flex flex-wrap items-center justify-between gap-2.5 border-b pb-3.5">
      <span class="text-title font-650 leading-tight">y3p</span>
      <span class="min-w-0 text-small text-muted-foreground">{{ context }}</span>
    </header>
    <h1 ref="heading" tabindex="-1" class="text-title font-650 leading-tight focus-visible:(shadow-none outline-none)">
      {{ title }}
    </h1>
    <slot />
    <div v-if="$slots.actions" class="mt-0.5 flex flex-wrap items-center gap-2.5">
      <slot name="actions" />
    </div>
  </component>
</template>
