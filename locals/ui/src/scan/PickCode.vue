<script setup lang="ts">
import type { FoundCode } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import Choice from '../import/Choice.vue'
import { problemTitle } from '../import/texts'
import Sheet from '../lib/Sheet.vue'
import { Button } from '../parts'

/** A picture had several codes. In the popup, or in the full page for a picture that was opened there. */
const { codes } = defineProps<{ codes: readonly FoundCode[], context?: string }>()
const emit = defineEmits<{
  /** Its place in `codes` */
  pick: [index: number]
  cancel: []
}>()

const listed = computed(() => codes.map(({ name, account, part, problem }, index) => ({
  index,
  name,
  problem: problem && problemTitle(problem),
  label: part
    ? t('scan.googleExport')
    : name || account || t('scan.unnamed'),
  hint: part
    ? t('scan.part', {
        number: String(part.number),
        count: String(part.count),
      })
    : (name && account) || undefined,
})))
const usable = computed(() => listed.value.filter(({ problem }) => !problem))
const others = computed(() => listed.value.filter(({ problem }) => problem))
</script>

<template>
  <Sheet :title="t('scan.found', { number: codes.length })" :context="context">
    <p>{{ usable.length ? t('scan.which') : t('scan.noneUsable') }}</p>
    <ul v-if="usable.length" class="grid gap-2.5">
      <li v-for="{ index, label, hint } in usable" :key="index">
        <Choice :label="label" :hint="hint" @click="emit('pick', index)" />
      </li>
    </ul>
    <ul v-if="others.length" class="grid gap-1 text-small text-muted-foreground">
      <li v-for="{ index, name, problem } in others" :key="index" class="wrap-anywhere">
        <span v-if="name" class="block font-650">{{ name }}</span>
        {{ problem }}
      </li>
    </ul>
    <div>
      <Button kind="quiet" data-back @click="emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </div>
  </Sheet>
</template>
