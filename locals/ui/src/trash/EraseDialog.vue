<script setup lang="ts">
import type { EntryView, Problem } from '../model'
import { t } from '@local/locales'
import { Notice } from '../parts'
import EntryLine from './EntryLine.vue'
import EraseQuestion from './EraseQuestion.vue'

/** Shows which entries would be erased, and asks. */
const { entries, drafts = 0 } = defineProps<{
  entries: EntryView[]
  /** How many unsaved forms of these entries go too. */
  drafts?: number
  erasing?: boolean
  problem?: Problem | null
}>()
defineEmits<{ erase: [ids: string[], alsoCopies: boolean] }>()
const open = defineModel<boolean>('open', { required: true })
</script>

<template>
  <EraseQuestion
    v-model:open="open"
    :title="t('trash.eraseTitle', { number: entries.length })"
    :description="t('trash.eraseAbout')"
    :cancel="t('trash.keep')"
    :action="t('trash.erase', { number: entries.length })"
    :erasing="erasing"
    :problem="problem"
    @erase="alsoCopies => $emit('erase', entries.map(({ id }) => id), alsoCopies)"
  >
    <ul :aria-label="t('trash.toErase')">
      <EntryLine v-for="entry in entries" :key="entry.id" :entry="entry" since />
    </ul>
    <Notice v-if="drafts" warning :title="t('trash.formsTitle', { number: drafts })">
      {{ t('trash.forms', { number: drafts }) }}
    </Notice>
  </EraseQuestion>
</template>
