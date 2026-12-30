<script setup lang="ts">
import type { NewKitView } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { dateText } from '../lib/texts'
import KitCode from './KitCode.vue'
import QrCode from './QrCode.vue'
import './print.css'

/** The sheet of paper. It is never on the screen, and nothing else of the page is on the paper. */
defineProps<{ vault: string, kit: NewKitView }>()

// With the year
const today = computed(() => dateText(Date.now(), 0))
</script>

<template>
  <Teleport to="body">
    <div data-printed-kit class="hidden bg-white text-black print:grid gap-5">
      <div>
        <p class="text-title font-650">
          {{ t('kit.printedTitle', { id: kit.id }) }}
        </p>
        <p>{{ t('kit.printedKind', { kind: kit.kind, vault, date: today }) }}</p>
      </div>
      <div class="flex items-center gap-8">
        <QrCode :drawing="kit.drawing" class="size-48" />
        <KitCode :code="kit.code" class="text-title" />
      </div>
      <div class="grid gap-2">
        <p>{{ t(kit.kind === 'strict' ? 'kit.printedStrict' : 'kit.printedNormal') }}</p>
        <p>{{ t('kit.printedNoEntries') }}</p>
        <p>{{ t('kit.printedUse') }}</p>
        <p>{{ t('kit.printedScan') }}</p>
      </div>
    </div>
  </Teleport>
</template>
