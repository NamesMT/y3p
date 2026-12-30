<script setup lang="ts">
import type { GoingView } from '../model'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Checkbox, Notice } from '../parts'
import EntryLine from '../trash/EntryLine.vue'

/** Before sync removes many entries that other devices removed. Nothing is chosen for the user. */
const { going } = defineProps<{
  vault: string
  going: GoingView[]
  /** What was to be kept does not fit any more. */
  tooLarge?: boolean
  working?: boolean
  problem?: string
}>()
const emit = defineEmits<{
  /** The ids of those to keep. All others go. */
  answer: [keep: string[]]
  later: []
}>()

const erased = computed(() => going.filter(({ how }) => how === 'erased').length)
const kept = ref(new Set<string>())
function keep(id: string, isKept: boolean) {
  const now = new Set(kept.value)
  if (isKept)
    now.add(id)
  else
    now.delete(id)
  kept.value = now
}
const all = computed(() => going.map(({ entry }) => entry.id))
const some = computed(() => all.value.filter(id => kept.value.has(id)))
</script>

<template>
  <Sheet :title="t('sync.goingTitle', { number: going.length })" :context="t('sync.context', { vault })">
    <p>
      {{ t('sync.going', { number: going.length }) }}
    </p>
    <Notice v-if="tooLarge" warning :title="t('sync.noRoomTitle')">
      {{ t('sync.noRoom') }}
    </Notice>
    <p v-if="erased" class="text-warning font-650">
      {{ erased === going.length ? t('sync.allErased') : t('sync.someErased', { number: erased }) }}
    </p>
    <p v-else>
      {{ t('sync.allTrashed') }}
    </p>
    <ul :aria-label="t('sync.goingList')">
      <EntryLine v-for="{ entry, how } in going" :key="entry.id" :entry="entry">
        <Checkbox :model-value="kept.has(entry.id)" :label="t('sync.keep')" :hint="how === 'erased' ? t('sync.orErased') : undefined" :disabled="working" @update:model-value="value => keep(entry.id, value === true)" />
      </EntryLine>
    </ul>
    <Problem :title="t('common.nothingChanged')" :text="problem" />
    <template #actions>
      <Button v-if="some.length < all.length" :loading="working" @click="emit('answer', all)">
        {{ t('sync.keepAll') }}
      </Button>
      <Button :kind="some.length < all.length ? 'quiet' : 'main'" :loading="working" @click="emit('answer', some)">
        {{ some.length === all.length ? t('sync.keepAll') : some.length ? t('sync.keepSome', { number: some.length }) : t('sync.removeAll') }}
      </Button>
      <Button kind="link" :disabled="working" data-back @click="$emit('later')">
        {{ t('sync.later') }}
      </Button>
    </template>
  </Sheet>
</template>
