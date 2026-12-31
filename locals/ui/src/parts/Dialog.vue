<script setup lang="ts">
import { t } from '@local/locales'
import { X } from '@lucide/vue'
import { DialogClose, DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'
import { watch } from 'vue'
import IconButton from './IconButton.vue'
import ToastHost from './ToastHost.vue'

/**
 * Escape, the X and a click beside it all only ask to close it, with `update:open`. The focus starts on the
 * first control, and goes back to where it was.
 */
defineProps<{ title: string, description?: string, /** Nothing closes it now. */ fixed?: boolean }>()
const open = defineModel<boolean>('open', { required: true })

let before: Element | null = null
watch(open, (isOpen) => {
  if (isOpen)
    before = document.activeElement
}, { flush: 'sync', immediate: true })

/** Reka does it too, but loses the focus when a dialog closes together with a question over it. */
function returnFocus() {
  setTimeout(() => {
    if (document.activeElement === document.body)
      (before as HTMLElement | null)?.focus()
  })
}
</script>

<template>
  <DialogRoot :open="open" @update:open="now => fixed || (open = now)">
    <DialogPortal>
      <DialogOverlay class="fixed inset-0 z-50 bg-black/50 data-[state=closed]:animate-hide data-[state=open]:animate-show" />
      <DialogContent
        v-bind="description ? {} : { 'aria-describedby': undefined }"
        class="fixed inset-0 z-50 m-auto h-fit max-h-[calc(100%-32px)] max-w-120 w-[calc(100%-32px)] flex flex-col overflow-hidden border border-input rounded-ctl bg-card data-[state=closed]:animate-hide data-[state=open]:animate-show"
        @close-auto-focus="returnFocus"
      >
        <div class="relative min-h-0 flex flex-col gap-4 overflow-y-auto p-5">
          <div class="pr-8">
            <DialogTitle class="text-title font-650 leading-tight wrap-anywhere">
              {{ title }}
            </DialogTitle>
            <DialogDescription v-if="description" class="mt-1.5 text-muted-foreground">
              {{ description }}
            </DialogDescription>
          </div>
          <slot />
          <div v-if="$slots.actions" class="flex flex-wrap gap-2">
            <slot name="actions" />
          </div>
          <DialogClose as-child>
            <IconButton :label="t('common.close')" :disabled="fixed" data-back class="absolute right-2.5 top-2.5 text-muted-foreground hover:text-foreground">
              <X />
            </IconButton>
          </DialogClose>
        </div>
        <ToastHost />
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
