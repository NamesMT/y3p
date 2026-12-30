<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from 'vue'
import { current, hosts } from './toast'

// Every dialog has one, and the toasts move into it. Outside of the dialog, a toast could be clicked, but not
// reached with the keyboard or a screen reader: the dialog keeps the focus and hides the rest of the page.
// They stand above what scrolls in the dialog, so that they never lie over a button.
// Reserve a line with its padding, border and top margin while the first toast loads.
const pending = !!current.value
const element = useTemplateRef('element')
let host: HTMLElement

/**
 * It keeps its height when a toast goes, until the dialog closes. Otherwise the buttons would move just then,
 * and a click could hit another one than it was meant for.
 */
let height = 0
const observer = new ResizeObserver(([entry]) => {
  if (entry!.contentRect.height <= height)
    return
  height = entry!.contentRect.height
  host.style.minHeight = `${height}px`
  // What scrolls got lower, so what has the focus may now be below its edge.
  if (host.parentElement!.contains(document.activeElement))
    document.activeElement!.scrollIntoView({ block: 'nearest' })
})

onMounted(() => {
  host = element.value!
  hosts.value = [...hosts.value, host]
  observer.observe(host)
})
onBeforeUnmount(() => {
  observer.disconnect()
  hosts.value = hosts.value.filter(other => other !== host)
})
</script>

<!-- The last element for the keyboard, so that a dialog starts on its own first control. -->
<template>
  <div ref="element" :class="pending && 'min-h-[calc(1lh+1.75rem+2px)]'" class="order-first shrink-0" />
</template>
