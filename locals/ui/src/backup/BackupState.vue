<script setup lang="ts">
import type { BackupView, KitView } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import { dateText } from '../lib/texts'
import { Button, Notice } from '../parts'
import { backupText } from './texts'

/** What is missing, with one next step, and what the backup hangs on. A part of the settings of a vault. */
const { vault, backup, kit } = defineProps<{
  vault: string
  /** `null` while the vault is locked: then nobody knows it. */
  backup: BackupView | null
  kit: KitView | null
  /** There, nobody uninstalls y3p to delete a vault. */
  isWebsite?: boolean
}>()
defineEmits<{ unlock: [], kit: [], export: [], password: [], restore: [], copies: [] }>()

const title = computed(() => backup?.state === 'none'
  ? t('backup.notBackedUp', { vault })
  : backup && backupText(backup))
const isFine = computed(() => backup?.state === 'fine' || backup?.state === 'synced')
const hasKit = computed(() => !!backup && (backup.state !== 'none' || backup.kitSaved))
</script>

<template>
  <div class="grid gap-4">
    <Notice v-if="!backup" :title="t('common.lockedVault', { vault })">
      {{ t('backup.lockedAbout') }}
      <template #actions>
        <Button @click="$emit('unlock')">
          {{ t('common.unlock') }}
        </Button>
      </template>
    </Notice>
    <Notice v-else :warning="!isFine" :title="title!">
      <template v-if="backup.state === 'behind'">
        {{ t('backup.behindAbout', { date: dateText(backup.exportedAt) }) }}
      </template>
      <template v-else-if="backup.state === 'unknown'">
        {{ t('backup.unknownAbout', { date: dateText(backup.exportedAt) }) }}
      </template>
      <template v-else-if="backup.state === 'fine'">
        {{ kit ? t('backup.kitOpens', { kit: kit.id }) : t('backup.yourKitOpens') }}
      </template>
      <template v-else-if="backup.state === 'synced'">
        {{ t('backup.syncedAbout', { kit: kit?.id ?? '' }) }}
      </template>
      <template v-else-if="hasKit">
        {{ t('backup.onlyKit', { kit: kit?.id ?? '' }) }}
      </template>
      <template v-else-if="kit">
        {{ t('backup.kitNotSaved', { kit: kit.id }) }}
      </template>
      <template v-else>
        {{ t('backup.kitFirst') }}
      </template>
      <template #actions>
        <Button v-if="hasKit" :kind="isFine ? 'quiet' : 'main'" @click="$emit('export')">
          {{ backup.state === 'none' || backup.state === 'synced' ? t('common.exportBackup') : t('common.exportNew') }}
        </Button>
        <Button v-else @click="$emit('kit')">
          {{ t('common.saveKit') }}
        </Button>
      </template>
    </Notice>
    <p>
      {{ isWebsite ? t('backup.keepAwayWeb') : t('backup.keepAway') }}
    </p>
    <p class="text-small text-muted-foreground">
      {{ t('backup.whatOpens') }}
    </p>
    <ul v-if="backup">
      <li class="flex flex-wrap items-center justify-between gap-3 border-b py-3">
        <div class="min-w-35 flex-1">
          <p class="wrap-anywhere hyphens-auto font-650">
            {{ t('common.recoveryKit') }}
          </p>
          <p class="text-small text-muted-foreground">
            <template v-if="kit">
              {{ kit.id }} · {{ t('backup.kitKind', { kind: kit.kind }) }} · {{ hasKit ? dateText(kit.createdAt) : t('backup.notConfirmed') }}
            </template>
            <template v-else>
              {{ t('backup.noKit') }}
            </template>
          </p>
        </div>
        <Button v-if="hasKit" kind="quiet" @click="$emit('kit')">
          {{ t('common.newKit') }}
        </Button>
      </li>
      <li class="flex flex-wrap items-center justify-between gap-3 border-b py-3">
        <div class="min-w-35 flex-1">
          <p class="font-650">
            {{ t('common.masterPassword') }}
          </p>
          <p class="text-small text-muted-foreground">
            {{ t('backup.passwordFor', { vault }) }}
          </p>
        </div>
        <Button kind="quiet" @click="$emit('password')">
          {{ t('common.changePassword') }}
        </Button>
      </li>
    </ul>
    <div class="flex flex-wrap gap-2.5">
      <Button kind="quiet" @click="$emit('restore')">
        {{ t('start.restore') }}
      </Button>
      <Button v-if="backup" kind="quiet" @click="$emit('copies')">
        {{ t('backup.copies') }}
      </Button>
    </div>
  </div>
</template>
