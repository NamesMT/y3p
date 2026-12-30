<script setup lang="ts">
import type { PopupProblem } from '../model'
import { t } from '@local/locales'
import { computed, useTemplateRef, watch } from 'vue'
import { speak } from '../lib/speak'
import { Button, Notice } from '../parts'
import { problemText } from './texts'

/**
 * Each with its way on. For the slot `top` of the list, which scrolls to a new one. Take a problem away before
 * trying again: only then is it new when it comes back.
 */
const { problems } = defineProps<{ problems: readonly PopupProblem[] }>()
defineEmits<{
  act: [problem: PopupProblem]
  /** Only of one that nothing can be done about */
  dismiss: [problem: PopupProblem]
}>()

const shown = computed(() => problems.map(problem => ({
  problem,
  ...problemText(problem),
})))

const root = useTemplateRef('root')
watch(() => shown.value.map(({ title }) => title), (titles, before = []) => {
  const added = titles.filter(title => !before.includes(title))
  added.forEach(speak)
  // After the list has scrolled to the row that the problem is about
  if (added.length)
    setTimeout(() => root.value?.children[titles.indexOf(added[0]!)]?.scrollIntoView({ block: 'nearest' }))
}, { immediate: true })
</script>

<template>
  <div v-if="shown.length" ref="root" class="mx-2 mt-1.5 mb-2 grid gap-2">
    <Notice v-for="{ problem, title, text, action } in shown" :key="problem.type" data-problem warning :title="title">
      {{ text }}
      <template #actions>
        <Button v-if="action" kind="quiet" @click="$emit('act', problem)">
          {{ action }}
        </Button>
        <Button v-else kind="quiet" @click="$emit('dismiss', problem)">
          {{ t('popup.ok') }}
        </Button>
      </template>
    </Notice>
  </div>
</template>
