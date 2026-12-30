<script setup lang="ts">
import {
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogOverlay,
  AlertDialogPortal,
  AlertDialogRoot,
  AlertDialogTitle,
} from 'reka-ui'
import Button from './Button.vue'
import ToastHost from './ToastHost.vue'

/**
 * A question that must be answered. The focus starts on `cancel`, the answer that changes nothing, which is
 * also what Escape means. The slot `actions` has an `AlertAction` for each other answer.
 */
defineProps<{ title: string, description: string, cancel: string }>()
const open = defineModel<boolean>('open', { required: true })
</script>

<template>
  <AlertDialogRoot v-model:open="open">
    <AlertDialogPortal>
      <AlertDialogOverlay class="fixed inset-0 z-50 bg-black/50 data-[state=closed]:animate-hide data-[state=open]:animate-show" />
      <AlertDialogContent class="fixed inset-0 z-50 m-auto h-fit max-h-[calc(100%-32px)] max-w-120 w-[calc(100%-32px)] flex flex-col overflow-hidden border border-input rounded-ctl bg-card data-[state=closed]:animate-hide data-[state=open]:animate-show">
        <div class="min-h-0 flex flex-col gap-4 overflow-y-auto p-5">
          <div>
            <AlertDialogTitle class="text-title font-650 leading-tight wrap-anywhere">
              {{ title }}
            </AlertDialogTitle>
            <AlertDialogDescription class="mt-2.5">
              {{ description }}
            </AlertDialogDescription>
          </div>
          <slot />
          <div class="flex flex-wrap gap-2.5">
            <AlertDialogCancel as-child>
              <Button kind="quiet" data-back>
                {{ cancel }}
              </Button>
            </AlertDialogCancel>
            <slot name="actions" />
          </div>
        </div>
        <ToastHost />
      </AlertDialogContent>
    </AlertDialogPortal>
  </AlertDialogRoot>
</template>
