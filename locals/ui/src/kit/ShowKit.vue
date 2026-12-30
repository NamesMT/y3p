<script setup lang="ts">
import type { NewKitView } from '../model'
import { t } from '@local/locales'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'
import KitCode from './KitCode.vue'
import PrintedKit from './PrintedKit.vue'
import QrCode from './QrCode.vue'

/** The only time that a kit is on the screen. `saved`: the user says so, and `CheckKit` asks. */
defineProps<{ vault: string, kit: NewKitView }>()
defineEmits<{ saved: [], skip: [] }>()

/** Firefox on Android cannot. */
const canPrint = 'print' in globalThis
const print = () => globalThis.print()
</script>

<template>
  <Sheet :title="t('kit.title', { id: kit.id })" :context="`${vault} · ${t('kit.kind', { kind: kit.kind })}`">
    <p>{{ t(kit.kind === 'strict' ? 'kit.showStrict' : 'kit.showNormal') }}</p>
    <div class="flex flex-wrap items-center gap-4.5 rounded-ctl bg-card p-4">
      <QrCode :drawing="kit.drawing" class="size-36" />
      <div class="min-w-0">
        <p class="mb-1 text-small text-muted-foreground">
          {{ t('kit.code') }}
        </p>
        <KitCode :code="kit.code" class="text-title" />
      </div>
    </div>
    <p>{{ t('kit.keep') }}</p>
    <Notice warning :title="t('kit.needsBackup')">
      {{ t('kit.needsBackupAbout') }}
    </Notice>
    <template #actions>
      <Button v-if="canPrint" @click="print">
        {{ t('kit.print') }}
      </Button>
      <Button :kind="canPrint ? 'quiet' : 'main'" @click="$emit('saved')">
        {{ t('kit.saved') }}
      </Button>
      <Button kind="link" @click="$emit('skip')">
        {{ t('common.skipForNow') }}
      </Button>
    </template>
    <PrintedKit :vault="vault" :kit="kit" />
  </Sheet>
</template>
