<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import { t } from '@local/locales'
import { Button, Notice } from '../parts'

/** Nothing matches the search. An empty vault has a screen of its own. */
defineProps<{ kind: EntryType }>()
defineEmits<{ clear: [] }>()
</script>

<template>
  <Notice :title="t('entry.noMatch', { kind })">
    {{ t('entry.noMatchAbout', { kind }) }}
    <template #actions>
      <Button kind="quiet" @click="$emit('clear')">
        {{ t('entry.clearSearch') }}
      </Button>
    </template>
  </Notice>
</template>
