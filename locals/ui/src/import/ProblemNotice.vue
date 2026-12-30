<script setup lang="ts">
import type { ReadProblem } from '../model'
import { computed } from 'vue'
import Problem from '../lib/Problem.vue'
import { problemAbout, problemTitle } from './texts'

/** Why a picture, link or file gave nothing. It speaks. What can be done goes in the slot. */
const { problem, nothing, notLink } = defineProps<{
  problem?: ReadProblem | null
  /** What helps here if no code was found */
  nothing?: string
  /** What helps here if a text is no setup link */
  notLink?: string
}>()

const said = computed(() => problem && {
  title: problemTitle(problem),
  text: (problem === 'nothing' && nothing) || (problem === 'notLink' && notLink) || problemAbout(problem),
})
</script>

<template>
  <Problem :title="said?.title ?? ''" :text="said?.text" :warning="problem !== 'repeated'">
    <template v-if="$slots.default" #actions>
      <slot />
    </template>
  </Problem>
</template>
