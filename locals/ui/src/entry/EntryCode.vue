<script setup lang="ts">
import type { Ref } from 'vue'
import type { Shown } from '../model'
import { computed } from 'vue'
import { useNow } from '../lib/clock'
import { codeText } from './texts'

/** The place of a code in a row. On its own, because all of them can change in the same second. */
const { shown } = defineProps<{ shown: Readonly<Ref<Shown | undefined>> }>()

const now = useNow()
/** A code that has changed since is not shown any more. */
const code = computed(() => shown.value && 'code' in shown.value && shown.value.until > now.value
  ? codeText(shown.value.code)
  : null)
</script>

<template>
  <span class="whitespace-nowrap text-code look-compact:(relative top-px) look-large:leading-[1.1]" :class="!code && 'look-large:tracking-[-0.1em]'" aria-hidden="true">{{ code ?? '••• •••' }}</span>
</template>
