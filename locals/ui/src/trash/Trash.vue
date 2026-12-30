<script setup lang="ts">
import type { DraftView, EntryView, Problem } from '../model'
import { t } from '@local/locales'
import { Trash2 } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { Button, IconButton } from '../parts'
import Pane from '../vault/Pane.vue'
import EntryLine from './EntryLine.vue'
import EraseDialog from './EraseDialog.vue'

/** Everything in the trash. Nothing is erased before `EraseDialog` has shown it and asked. */
const { entries, due, drafts = [] } = defineProps<{
  entries: EntryView[]
  /** The ids of those that have been there for 30 days. None while the clock looks wrong. */
  due: string[]
  /** Unsaved forms, also of other entries. Only those that the question has named are given to `erase`. */
  drafts?: readonly DraftView[]
  readOnly?: boolean
  erasing?: boolean
  problem?: Problem | null
}>()
const emit = defineEmits<{
  restore: [id: string]
  /** The question is about to be asked: `drafts` should be right now. */
  review: []
  erase: [ids: string[], alsoCopies: boolean, drafts: string[]]
}>()

const dueEntries = computed(() => entries.filter(({ id }) => due.includes(id)))
const chosen = ref<EntryView[]>([])
const asks = ref(false)
function review(what: EntryView[]) {
  chosen.value = what
  asks.value = true
  emit('review')
}
const lost = computed(() => drafts.filter(({ entry }) => chosen.value.some(({ id }) => id === entry)).map(({ id }) => id))
// Those are erased, or restored in another tab.
watch(() => entries, () => {
  const left = chosen.value.filter(({ id }) => entries.some(entry => entry.id === id))
  if (left.length < chosen.value.length)
    asks.value = false
})
</script>

<template>
  <Pane :title="t('trash.title')">
    <p v-if="!entries.length" class="text-muted-foreground">
      {{ t('trash.empty') }}
    </p>
    <template v-else>
      <p>
        {{ dueEntries.length ? t('trash.due', { number: dueEntries.length }) : t('trash.nothingYet') }}
      </p>
      <ul :aria-label="t('trash.list')">
        <EntryLine v-for="entry in entries" :key="entry.id" :entry="entry" since>
          <div v-if="!readOnly" class="flex items-center gap-1">
            <Button kind="quiet" :aria-label="t('trash.restoreOne', { name: entry.name })" @click="$emit('restore', entry.id)">
              {{ t('trash.restore') }}
            </Button>
            <IconButton :label="t('trash.eraseOne', { name: entry.name })" class="text-muted-foreground hover:text-foreground" @click="review([entry])">
              <Trash2 />
            </IconButton>
          </div>
        </EntryLine>
      </ul>
      <div v-if="!readOnly">
        <Button kind="danger" @click="review(dueEntries.length ? dueEntries : entries)">
          {{ dueEntries.length ? t('trash.review') : t('trash.emptyIt') }}
        </Button>
      </div>
    </template>
    <EraseDialog v-model:open="asks" :entries="chosen" :drafts="lost.length" :erasing="erasing" :problem="problem" @erase="(ids, alsoCopies) => $emit('erase', ids, alsoCopies, lost)" />
  </Pane>
</template>
