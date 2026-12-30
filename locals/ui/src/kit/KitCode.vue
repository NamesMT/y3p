<script setup lang="ts">
import { groupsOf } from './code'

defineProps<{ code: string }>()
</script>

<!-- Two rows of three. `CheckKit` says how to count them, which is also right where there is room for only two. -->
<template>
  <ol class="grid grid-cols-[repeat(auto-fit,4.3em)] max-w-full w-[13.8em] gap-x-[0.4em] gap-y-1.5 font-semibold tracking-wide">
    <li v-for="(group, i) in groupsOf(code)" :key="i">
      {{ group }}
    </li>
  </ol>
</template>
