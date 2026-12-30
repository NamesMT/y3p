<script setup lang="ts">
import { DismissableLayerBranch, DropdownMenuContent, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from 'reka-ui'
import { ref, useTemplateRef } from 'vue'

/** The slot `trigger` has the button, and the other one `MenuItem`, `MenuChoices` and `MenuSeparator`. */
const { align = 'start' } = defineProps<{ align?: 'start' | 'end' }>()

const open = ref(false)
const trigger = useTemplateRef<InstanceType<typeof DropdownMenuTrigger>>('trigger')

function focusTrigger() {
  let button = trigger.value!.$el
  // An `IconButton` begins with an empty text node.
  if (!(button instanceof HTMLElement))
    button = button.nextElementSibling
  button.focus()
}

/** The menu stands at the end of the page. Tab goes on from the button instead, and that closes the menu. */
function leaveFromTrigger() {
  focusTrigger()
  open.value = false
}

/** Before the item does its work: a dialog that it opens gives the focus back to what has it now. */
function leaveFromItem({ target }: MouseEvent) {
  if ((target as Element).closest('[role^=menuitem]'))
    focusTrigger()
}
</script>

<!--
  Not modal, because a modal menu of Reka swallows Tab. The layer behind it takes the clicks beside the menu.
  As a branch, it is no place outside of a dialog below, which would close too.
-->
<template>
  <DropdownMenuRoot v-model:open="open" :modal="false">
    <DropdownMenuTrigger ref="trigger" as-child>
      <slot name="trigger" />
    </DropdownMenuTrigger>
    <DropdownMenuPortal>
      <DismissableLayerBranch v-if="open" class="pointer-events-auto fixed inset-0 z-50" @mousedown.prevent @click="open = false" />
      <DropdownMenuContent
        :align="align"
        :side-offset="6"
        :collision-padding="8"
        class="z-50 max-h-[var(--reka-dropdown-menu-content-available-height)] max-w-[calc(100vw-16px)] min-w-50 animate-show overflow-y-auto border border-input rounded-ctl bg-background p-1.25 shadow-float"
        @keydown.tab.capture="leaveFromTrigger"
        @click.capture="leaveFromItem"
      >
        <slot />
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>
