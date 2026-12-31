<script setup lang="ts">
import type { EntryView } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import EntryTile from '../entry/EntryTile.vue'
import { entryName } from '../entry/texts'
import { dateText } from '../lib/texts'
import LockMark from '../locked/LockMark.vue'
import { isPasskeyOnly } from '../site-passkeys/entry'
import { kindName } from '../vault/texts'

/** Names an entry in a list of the trash. The slot has its buttons. */
const { entry, since } = defineProps<{
  entry: EntryView
  /** Also says since when it has been in the trash. */
  since?: boolean
}>()

const about = computed(() => [
  entry.sitePasskey && t('sitePasskeys.inEntry'),
  !isPasskeyOnly(entry) && entry.kind && kindName(entry.kind),
  entry.account,
  since && entry.inTrashSince !== null && t('trash.since', {
    date: dateText(entry.inTrashSince),
  }),
].filter(Boolean).join(' · '))
</script>

<template>
  <li class="flex flex-wrap items-center gap-3 border-b py-3 look-compact:py-1.5">
    <EntryTile :entry="entry" />
    <div class="min-w-0 flex-1 basis-35 wrap-anywhere">
      <b class="font-650"><bdi>{{ entryName(entry) }}</bdi><LockMark v-if="entry.locked" class="ml-1" /></b>
      <p class="text-small text-muted-foreground">
        {{ about }}
      </p>
    </div>
    <slot />
    <p v-if="entry.sitePasskey" class="basis-full text-small wrap-anywhere">
      {{ t('sitePasskeys.trashText') }}
    </p>
  </li>
</template>
