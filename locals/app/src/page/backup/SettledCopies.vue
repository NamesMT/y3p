<script setup lang="ts">
import type { Done } from '../../useBackup'
import { t } from '@local/locales'
import { Button, listText, Notice, Sheet } from '@local/ui'
import { computed } from 'vue'

/** After a restore, or after the user chose between two states: what was lost, and what can still be compared. */
const { vault, done } = defineProps<{ vault: string, done: Done }>()
defineEmits<{ compare: [], close: [] }>()

const title = computed(() => done.what === 'restored'
  ? t('backup.restored', { vault })
  : t('compare.settled', { what: done.what, vault }))
</script>

<template>
  <Sheet :title="title" :context="vault">
    <Notice v-if="done.oldCopyLeft" warning :title="t('compare.oldOpens')">
      {{ t('compare.oldOpensAbout', { vault }) }}
    </Notice>
    <Notice v-if="done.notRemoved.length" warning :title="t('compare.devicesBack')">
      {{ t('compare.devicesBackAbout', { vault, names: listText(done.notRemoved.map(name => name || t('sync.unnamedInText'))) }) }}
    </Notice>
    <p v-if="done.deleted">
      {{ t('compare.deleted', { number: done.deleted }) }}
    </p>
    <p v-if="done.other !== null">
      {{ t('compare.keptOther', { vault }) }}
    </p>
    <template #actions>
      <Button v-if="done.other !== null" @click="$emit('compare')">
        {{ t('compare.compareThem') }}
      </Button>
      <Button :kind="done.other === null ? 'main' : 'quiet'" data-back @click="$emit('close')">
        {{ done.other === null ? t('common.done') : t('common.notNow') }}
      </Button>
    </template>
  </Sheet>
</template>
