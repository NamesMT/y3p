<script setup lang="ts">
import { AlertDialogAction } from 'reka-ui'
import Button from './Button.vue'

/** An answer in an `AlertDialog`, which it closes. An answer that can fail is an ordinary `Button`. */
const { kind = 'main' } = defineProps<{ kind?: 'main' | 'quiet' | 'danger' }>()
</script>

<template>
  <AlertDialogAction as-child>
    <Button :kind="kind">
      <slot />
    </Button>
  </AlertDialogAction>
</template>
