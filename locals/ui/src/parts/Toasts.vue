<script setup lang="ts">
import { ToastAction, ToastDescription, ToastPortal, ToastProvider, ToastRoot, ToastViewport } from 'reka-ui'
import { nextTick } from 'vue'
import { current, hosts } from './toast'

/** The toasts of a page, for `PageParts` alone. */
defineProps<{ popup?: boolean }>()

let before: Element | null = null
function rememberFocus({ relatedTarget, currentTarget }: FocusEvent) {
  if (!(currentTarget as Element).contains(relatedTarget as Element | null))
    before = relatedTarget as Element | null
}

const isInToasts = () => !!document.activeElement?.closest('[data-toasts]')

/** Closes the toast. If the focus was in it, it goes back to where it was. */
async function close() {
  const hadFocus = isInToasts()
  current.value = undefined
  await nextTick()
  // The action of the toast may have moved it.
  if (hadFocus && (isInToasts() || document.activeElement === document.body) && before?.isConnected)
    (before as HTMLElement).focus()
}
</script>

<!--
  Reka's toasts speak from their place in the page, which an open dialog hides. So that place is always
  hidden, and `PageParts` has an element that speaks.
-->
<template>
  <ToastProvider :duration="8000" swipe-direction="down">
    <div aria-hidden="true">
      <ToastRoot
        v-if="current"
        :key="current.id"
        :class="hosts.length && 'm-2 mb-0'"
        class="pointer-events-auto flex animate-show flex-wrap items-center gap-x-3 border border-transparent rounded-ctl bg-foreground px-3.5 py-2.5 text-background focus-visible:(-outline-offset-5 outline-background)"
        @update:open="open => open || close()"
      >
        <ToastDescription class="min-w-0 flex-1 wrap-anywhere">
          {{ current.text }}
        </ToastDescription>
        <ToastAction
          v-if="current.action"
          :alt-text="current.action.label"
          class="cursor-pointer rounded-sm font-650 underline underline-offset-3 focus-visible:outline-background"
          @click="current.action.run()"
        >
          {{ current.action.label }}
        </ToastAction>
      </ToastRoot>
    </div>
    <ToastPortal :to="hosts.at(-1) ?? 'body'">
      <ToastViewport
        data-toasts
        class="pointer-events-none"
        :class="!hosts.length && ['fixed right-4 z-60', popup ? 'bottom-16 left-4' : 'bottom-[calc(16px+env(safe-area-inset-bottom))] w-75 max-md:(left-4 w-auto)']"
        @focusin="rememberFocus"
      />
    </ToastPortal>
  </ToastProvider>
</template>
