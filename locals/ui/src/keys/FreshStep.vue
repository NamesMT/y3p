<script setup lang="ts">
defineProps<{ title: string, state?: string }>()
</script>

<template>
  <li class="border-b py-4 first:pt-0">
    <div class="flex flex-wrap items-baseline justify-between gap-x-3">
      <h2 class="font-650">
        {{ title }}
      </h2>
      <span v-if="state" class="text-small text-muted-foreground font-560">{{ state }}</span>
    </div>
    <div class="mt-1.25 grid grid-cols-1 justify-items-start gap-2.5">
      <slot />
    </div>
  </li>
</template>
