<script setup lang="ts">
import type { CopiedVault } from './copied'
import { t } from '@local/locales'
import { nameOf } from '../compare/texts'
import { Notice } from '../parts'

defineProps<{ oldVault: string, name: string, drafts: number, newer: CopiedVault['newer'] }>()
</script>

<template>
  <Notice v-if="drafts" warning :title="t('keys.formsLeft', { number: drafts })">
    {{ t('keys.formsLeftAbout', { number: drafts, vault: oldVault, name }) }}
  </Notice>
  <Notice v-if="!newer" warning :title="t('keys.maybeChanged', { vault: oldVault })">
    {{ t('keys.maybeChangedAbout') }}
  </Notice>
  <Notice v-else-if="newer.entries.length || newer.others" warning :title="t('keys.hasChanged', { vault: oldVault })">
    <template v-if="newer.entries.length">
      {{ t('keys.newEntries', { vault: oldVault, name }) }}
      <ul class="mt-1.25 list-disc pl-5">
        <li v-for="entry in newer.entries" :key="entry.id">
          {{ nameOf(entry) }}
        </li>
      </ul>
    </template>
    <p v-if="newer.others">
      {{ t('keys.smallChanges', { number: newer.others }) }}
    </p>
  </Notice>
</template>
