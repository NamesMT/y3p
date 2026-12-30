<script setup lang="ts">
import type { VaultView } from '../model'
import { address } from '../entry/texts'
import T from '../lib/T.vue'
import { vaultName } from '../lock/texts'

/** Leads to another open vault that has an entry for this website, when this one has none. */
defineProps<{ vault: VaultView, website: string }>()
defineEmits<{ switch: [number: number] }>()
</script>

<template>
  <button
    type="button"
    class="mx-2 mb-1.5 min-h-8 max-w-[calc(100%-16px)] cursor-pointer rounded-sm text-left text-small text-muted-foreground underline underline-offset-3 wrap-anywhere hover:text-foreground"
    @click="$emit('switch', vault.number)"
  >
    <T k="popup.otherVault" :v="{ vault: vaultName(vault), website: address(website) }">
      <template #vault="{ text }">
        <bdi>{{ text }}</bdi>
      </template>
      <template #website="{ text }">
        <bdi dir="ltr">{{ text }}</bdi>
      </template>
    </T>
  </button>
</template>
