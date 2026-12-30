<script setup lang="ts">
import type { KeysSaved } from '../model'
import { t } from '@local/locales'
import { computed, onMounted } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { speak } from '../lib/speak'
import { Button, Notice } from '../parts'

/** After a new password or kit. The slot says what old backups still open with. */
const { what, result } = defineProps<{
  title: string
  vault: string
  what: 'password' | 'kit'
  result: KeysSaved
  working?: boolean
  /** Why the older copy could not be changed at the last try */
  problem?: string
  /** A new backup would not help yet. */
  noExport?: boolean
}>()
defineEmits<{ export: [], again: [], done: [] }>()

const leftTitle = computed(() => t('keys.oldCopy', { what }))
onMounted(() => result.oldCopyLeft && speak(leftTitle.value))
</script>

<template>
  <Sheet :title="title" :context="vault">
    <Notice v-if="result.oldCopyLeft" warning :title="leftTitle">
      {{ t('keys.oldCopyAbout', { what }) }}
      <template #actions>
        <Button kind="quiet" :loading="working" @click="$emit('again')">
          {{ t('common.tryAgain') }}
        </Button>
      </template>
    </Notice>
    <Problem v-if="result.oldCopyLeft" :title="t('keys.oldCopyNotChanged')" :text="problem" />
    <p v-if="result.deleted">
      {{ t('keys.copiesDeleted', { number: result.deleted }) }}
    </p>
    <slot />
    <template #actions>
      <Button v-if="!noExport" :disabled="working" @click="$emit('export')">
        {{ t('common.exportNew') }}
      </Button>
      <Button :kind="noExport ? 'main' : 'quiet'" :disabled="working" data-back @click="$emit('done')">
        {{ t('common.done') }}
      </Button>
    </template>
  </Sheet>
</template>
