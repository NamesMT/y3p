<script setup lang="ts">
/** An entry in a list, placed as each look does it. The slot has the button beside it. */
defineProps<{ name: string, account?: string, code: string }>()
</script>

<template>
  <li class="mb-rowgap min-h-row flex items-center rounded-ctl pr-1 hover:bg-card look-large:bg-card look-compact:odd:bg-card">
    <div class="min-w-0 flex flex-1 items-center gap-2.5 px-2 look-large:(gap-3 px-3 py-2)">
      <span class="size-tile grid shrink-0 place-items-center rounded-[30%] bg-foreground text-background font-bold leading-none" aria-hidden="true">{{ name[0] }}</span>
      <div class="min-w-0 flex flex-1 items-center gap-2.5 look-large:(flex-col items-start gap-0)">
        <div class="min-w-0 flex-1 wrap-anywhere look-large:(max-w-full flex-none)">
          <b class="font-semibold">{{ name }}</b>
          <span v-if="account" class="ml-1.5 text-small text-muted-foreground look-calm:(ml-0 block)">{{ account }}</span>
        </div>
        <span class="whitespace-nowrap text-code look-large:leading-[1.1]">{{ code }}</span>
      </div>
    </div>
    <slot />
  </li>
</template>
