<script setup lang="ts">
import type { CopiedVault } from './copied'
import { t } from '@local/locales'
import { computed } from 'vue'
import { nameOf } from '../compare/texts'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'

/** What came into the new vault and what did not, and then what is still to do. */
const { result } = defineProps<{
  result: CopiedVault
  /** Where the entries came from, if that was a vault and not a backup. It can be removed. */
  oldVault?: string
}>()
/** `kit`: on to what is missing of kit and backup */
defineEmits<{ kit: [], remove: [], done: [] }>()

const title = computed(() => {
  if (result.isBackedUp)
    return t('keys.leftToDo')
  return result.isWhole
    ? t('keys.allCopied')
    : t('keys.notAllCopied')
})
</script>

<template>
  <Sheet :title="title" :context="result.name">
    <p v-if="!result.isBackedUp">
      {{ oldVault
        ? t('keys.copiedFromVault', { name: result.name, number: result.copied, vault: oldVault })
        : t('keys.copiedFromBackup', { name: result.name, number: result.copied }) }}
    </p>
    <Notice v-if="result.refused.length" warning :title="t('keys.refused', { number: result.refused.length })">
      {{ oldVault
        ? t('keys.refusedInVault', { number: result.refused.length, vault: oldVault })
        : t('keys.refusedInBackup', { number: result.refused.length }) }}
      <ul class="mt-1.25 list-disc pl-5">
        <li v-for="entry in result.refused" :key="entry.id">
          {{ nameOf(entry) }}
        </li>
      </ul>
    </Notice>
    <Notice v-if="result.hasUnknown" warning :title="t('keys.unknown')">
      {{ oldVault ? t('keys.unknownInVault', { vault: oldVault }) : t('keys.unknownInBackup') }}
    </Notice>
    <!-- A backup has no forms, and doesn't change. -->
    <template v-if="oldVault">
      <Notice v-if="result.drafts" warning :title="t('keys.formsLeft', { number: result.drafts })">
        {{ t('keys.formsLeftAbout', { number: result.drafts, vault: oldVault, name: result.name }) }}
      </Notice>
      <Notice v-if="!result.newer" warning :title="t('keys.maybeChanged', { vault: oldVault })">
        {{ t('keys.maybeChangedAbout') }}
      </Notice>
      <Notice v-else-if="result.newer.entries.length || result.newer.others" warning :title="t('keys.hasChanged', { vault: oldVault })">
        <template v-if="result.newer.entries.length">
          {{ t('keys.newEntries', { vault: oldVault, name: result.name }) }}
          <ul class="mt-1.25 list-disc pl-5">
            <li v-for="entry in result.newer.entries" :key="entry.id">
              {{ nameOf(entry) }}
            </li>
          </ul>
        </template>
        <p v-if="result.newer.others">
          {{ t('keys.smallChanges', { number: result.newer.others }) }}
        </p>
      </Notice>
    </template>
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
    <template v-else-if="oldVault">
      <p>{{ t('keys.changeOnWebsites', { vault: oldVault }) }}</p>
      <p v-if="!result.isWhole">
        {{ t('keys.keepUntil', { left: result.refused.length ? 'entries' : 'other', vault: oldVault }) }}
      </p>
      <p v-else>
        {{ result.trash
          ? t('keys.notNeededButTrash', { number: result.trash, vault: oldVault })
          : t('keys.notNeeded', { vault: oldVault }) }}
      </p>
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
        <Button v-if="oldVault && result.isWhole" @click="$emit('remove')">
          {{ t('common.removeVault', { vault: oldVault }) }}
        </Button>
        <Button :kind="oldVault && result.isWhole ? 'quiet' : 'main'" data-back @click="$emit('done')">
          {{ oldVault ? t('keys.keepBoth') : t('common.done') }}
        </Button>
      </template>
    </template>
  </Sheet>
</template>
