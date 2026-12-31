<script setup lang="ts">
import type { EntryView } from '../model'
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { entryName } from '../entry/texts'
import { Button } from '../parts'
import { useSafeButtons } from './safe'
import SiteName from './SiteName.vue'

defineProps<{
  entries: EntryView[]
  website: PasskeyWebsite
  details?: { name: string, displayName: string }
}>()
defineEmits<{ review: [id: string], dismiss: [] }>()
const safe = useSafeButtons()
</script>

<template>
  <section class="grid grid-cols-1 gap-2 border-b px-edge py-3 wrap-anywhere" @click.capture="safe" @keydown.capture="safe" @keyup.capture="safe">
    <h2><SiteName :website="website" /></h2>
    <p>{{ t(details ? 'signals.details' : 'signals.missing') }}</p>
    <p v-if="details" class="max-h-24 overflow-auto">
      <bdi>{{ details.name }}</bdi> · <bdi>{{ details.displayName }}</bdi>
    </p>
    <div class="max-h-40 grid gap-2 overflow-auto">
      <div v-for="entry in entries" :key="entry.id" class="flex items-center justify-between gap-2">
        <p>
          <bdi>{{ entryName(entry) }}</bdi><template v-if="entry.sitePasskey?.userName">
            · <bdi>{{ entry.sitePasskey.userName }}</bdi>
          </template>
        </p>
        <Button :aria-label="`${t('trash.lookNow')} ${entryName(entry)}`" @click="$emit('review', entry.id)">
          {{ t('trash.lookNow') }}
        </Button>
      </div>
    </div>
    <Button kind="quiet" @click="$emit('dismiss')">
      {{ t('common.close') }}
    </Button>
  </section>
</template>
