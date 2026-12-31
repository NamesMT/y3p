<script setup lang="ts">
import type { CopiedVault } from './copied'
import { t } from '@local/locales'
import { computed } from 'vue'
import { nameOf } from '../compare/texts'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'
import CopyLeft from './CopyLeft.vue'

/** What came into the new vault and what did not. After kit and backup, `FreshKeys` says what is left to do. */
const { result, oldVault } = defineProps<{
  result: CopiedVault
  /** Where the entries came from, if that was a vault and not a backup */
  oldVault?: string
}>()
/** `kit`: on to what is missing of kit and backup */
defineEmits<{ kit: [], done: [] }>()

const title = computed(() => {
  if (result.isBackedUp)
    return t('keys.leftToDo')
  return result.isWhole
    ? t('keys.allCopied')
    : t('keys.notAllCopied')
})

/** What only a newer version understands, and entries with a secret that does not open although the key is right */
const refused = computed(() => {
  const newer = result.refused.filter(({ canEdit }) => !canEdit)
  const damaged = result.refused.filter(({ canEdit }) => canEdit)
  return [
    {
      about: oldVault
        ? t('keys.refusedInVault', { number: newer.length, vault: oldVault })
        : t('keys.refusedInBackup', { number: newer.length }),
      entries: newer,
    },
    {
      about: oldVault
        ? t('locked.notCopied', { number: damaged.length, vault: oldVault })
        : t('locked.notCopiedBackup', { number: damaged.length }),
      entries: damaged,
    },
  ].filter(({ entries }) => entries.length)
})
</script>

<template>
  <Sheet :title="title" :context="result.name">
    <p v-if="!result.isBackedUp">
      {{ oldVault
        ? t('keys.copiedFromVault', { name: result.name, number: result.copied, vault: oldVault })
        : t('keys.copiedFromBackup', { name: result.name, number: result.copied }) }}
    </p>
    <Notice v-for="{ about, entries } in refused" :key="about" warning :title="t('keys.refused', { number: entries.length })">
      {{ about }}
      <ul class="mt-1.25 list-disc pl-5">
        <li v-for="entry in entries" :key="entry.id">
          {{ nameOf(entry) }}
        </li>
      </ul>
    </Notice>
    <Notice v-if="result.hasUnknown" warning :title="t('keys.unknown')">
      {{ oldVault ? t('keys.unknownInVault', { vault: oldVault }) : t('keys.unknownInBackup') }}
    </Notice>
    <!-- A backup has no forms, and doesn't change. -->
    <CopyLeft v-if="oldVault" :old-vault="oldVault" :name="result.name" :drafts="result.drafts" :newer="result.newer" />
    <template v-if="!result.isBackedUp">
      <Notice v-if="result.conflicts.length" :title="t('versions.conflict')">
        {{ t('keys.conflictsAbout', { name: result.name }) }}
        <ul class="mt-1.25 list-disc pl-5">
          <li v-for="entry in result.conflicts" :key="entry.id">
            {{ nameOf(entry) }}
          </li>
        </ul>
      </Notice>
      <p>{{ t(result.hasKit ? 'keys.needsBackup' : 'keys.needsKit', { name: result.name }) }}</p>
    </template>
    <template #actions>
      <template v-if="!result.isBackedUp">
        <Button @click="$emit('kit')">
          {{ result.hasKit ? t('common.exportBackup') : t('common.saveKit') }}
        </Button>
        <Button kind="link" data-back @click="$emit('done')">
          {{ t('common.notNow') }}
        </Button>
      </template>
      <template v-else>
        <Button data-back @click="$emit('done')">
          {{ t('common.done') }}
        </Button>
      </template>
    </template>
  </Sheet>
</template>
