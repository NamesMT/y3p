<script setup lang="ts">
import type { EarlierCopyView } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import Sheet from '../lib/Sheet.vue'
import { momentText } from '../lib/texts'
import { Button } from '../parts'

const { copies } = defineProps<{ vault: string, copies: EarlierCopyView[] }>()
defineEmits<{ compare: [id: string], back: [] }>()

const newestFirst = computed(() => [...copies].sort((a, b) => b.savedAt - a.savedAt))
/** With seconds for those that would look the same */
const moments = computed(() => copies.map(({ id, savedAt }) => ({
  id,
  text: momentText(savedAt),
})))
function momentOf(id: string, savedAt: number) {
  const text = momentText(savedAt)
  return moments.value.some(other => other.id !== id && other.text === text)
    ? momentText(savedAt, undefined, true)
    : text
}
</script>

<template>
  <Sheet :title="t('backup.copies')" :context="vault">
    <p>
      {{ t('compare.copiesAbout', { vault }) }}
    </p>
    <ul v-if="copies.length" class="border-t">
      <li v-for="{ id, savedAt, before: reason, readable } in newestFirst" :key="id" class="flex flex-wrap items-center gap-3 border-b py-3">
        <div class="min-w-35 flex-1">
          <b class="font-650">{{ momentOf(id, savedAt) }}</b>
          <p v-if="reason" class="text-small text-muted-foreground">
            {{ t('compare.before', { reason }) }}
          </p>
          <p v-if="!readable" class="text-small text-warning font-semibold">
            {{ t('compare.copyUnreadable') }}
          </p>
        </div>
        <Button v-if="readable" kind="quiet" :aria-label="t('compare.compareOne', { date: momentOf(id, savedAt) })" @click="$emit('compare', id)">
          {{ t('compare.compare') }}
        </Button>
      </li>
    </ul>
    <p v-else>
      {{ t('compare.noCopies') }}
    </p>
    <p class="text-small text-muted-foreground">
      {{ t('compare.noBackup') }}
    </p>
    <template #actions>
      <Button kind="quiet" data-back @click="$emit('back')">
        {{ t('common.back') }}
      </Button>
    </template>
  </Sheet>
</template>
