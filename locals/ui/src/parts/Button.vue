<script setup lang="ts">
import { useEarly } from '../lib/early'

const { kind = 'main', type = 'button', loading = false } = defineProps<{
  /** `main` once in a place, `quiet` for the others, `danger` for what cannot be undone. */
  kind?: 'main' | 'quiet' | 'danger' | 'link'
  type?: 'button' | 'submit'
  /** Something runs. A click does nothing then, but the button keeps the focus. */
  loading?: boolean
}>()

const kinds = {
  main: 'min-h-ctl rounded-ctl border-foreground bg-primary px-4 look-compact:px-2.5 font-650 text-primary-foreground underline-offset-3 hover:underline',
  quiet: 'min-h-ctl rounded-ctl border-input px-4 look-compact:px-2.5 font-650 hover:bg-card',
  danger: 'min-h-ctl rounded-ctl border-warning px-4 look-compact:px-2.5 font-650 text-warning hover:bg-card',
  link: 'min-h-8 pointer-coarse:min-h-11 rounded border-transparent text-small font-560 underline underline-offset-3',
}

const early = useEarly()

function stopWhileLoading(event: MouseEvent) {
  if (loading) {
    event.preventDefault()
    event.stopImmediatePropagation()
  }
}
</script>

<template>
  <button
    :type="type"
    :aria-disabled="loading || early || undefined"
    class="inline-flex max-w-full cursor-pointer items-center justify-center gap-2 border py-1.75 look-compact:py-0.75 text-center leading-tight wrap-anywhere disabled:(cursor-default opacity-50) aria-disabled:cursor-default"
    :class="[kinds[kind], early && 'opacity-50']"
    @click.capture="stopWhileLoading"
  >
    <span
      v-if="loading"
      class="size-4 shrink-0 animate-spin rounded-full border-2 border-current border-r-transparent"
      aria-hidden="true"
    />
    <slot />
  </button>
</template>
