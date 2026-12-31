<script setup lang="ts">
import type { SyncNote, SyncView } from '../model'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import { useNow } from '../lib/clock'
import RenameDialog from '../lib/RenameDialog.vue'
import { listText } from '../lib/texts'
import { Button, Notice } from '../parts'
import { sameName } from '../popup/texts'
import { cloudOf } from './clouds'
import { lastSyncText, noteText, offlineText, pauseText, syncText, whereText } from './texts'

/** Where a vault is synced, how that goes, and what can be done. A part of the settings of a vault. */
const { sync, entries = {} } = defineProps<{
  vault: string
  open: boolean
  readOnly?: boolean
  /** `null` without sync */
  sync: SyncView | null
  /** The names of the entries, by their ids */
  entries?: Record<string, string>
  /** The old place is being read or emptied. */
  working?: boolean
  /** While a new name of this device is saved */
  renaming?: boolean
  /** Why it was not saved. Nothing before each new try. */
  problem?: string
}>()
defineEmits<{
  unlock: []
  connect: []
  now: []
  addDevice: []
  confirm: []
  /** What the reason of a pause asks for: see `pauseText`. */
  review: []
  allow: []
  signIn: []
  join: []
  /** To the page where the vault can be removed */
  manage: []
  /** The user has read what sync found out. */
  dismiss: [type: SyncNote['type']]
  /** Who has the vault */
  devices: []
  /** Takes over what removed devices saved since. */
  trust: [ids: string[]]
  stop: []
  /** To another storage, or with another key. `code`: at once to where an update code is typed. */
  move: [code: boolean]
  updateCodes: []
  /** Ends with the storage from before. */
  leaveOld: [files: boolean]
  /** This device */
  rename: [name: string]
}>()

const now = useNow()
const pause = computed(() => sync?.state.type === 'paused'
  ? pauseText(sync.state.why, sync)
  : null)
const namesOf = (ids: string[]) => ids.map(id => sync?.devices[id] || t('sync.unknownInList'))
const unread = computed(() => sync?.state.type === 'partly'
  ? namesOf(sync.state.unread)
  : [])
const notes = computed(() => sync?.notes.map(note => ({
  type: note.type,
  ids: note.ids,
  ...noteText(note, note.type === 'back'
    ? entries
    : sync.devices),
})) ?? [])
const waiting = computed(() => namesOf(sync?.waiting ?? []))
/** These ask for something else first. */
const canMove = computed(() => sync?.state.type !== 'paused' || !['removed', 'freshKeys', 'permission'].includes(sync.state.why))
const isRenaming = ref(false)
const asksForAccess = computed(() => !!sync && (sync.newPassword || sync.newKit))
</script>

<template>
  <div class="grid gap-4">
    <Notice v-if="!open" :title="t('common.lockedVault', { vault })">
      {{ t('sync.locked') }}
      <template #actions>
        <Button @click="$emit('unlock')">
          {{ t('common.unlock') }}
        </Button>
      </template>
    </Notice>
    <template v-else-if="!sync">
      <p>
        {{ t('sync.onlyHere', { vault }) }}
      </p>
      <p v-if="readOnly">
        {{ t('sync.readOnly') }}
      </p>
      <div v-else>
        <Button @click="$emit('connect')">
          {{ t('sync.setUp') }}
        </Button>
      </div>
    </template>
    <template v-else>
      <Notice v-if="asksForAccess" warning :title="syncText(sync, now).text">
        {{ t('sync.accessChanged') }}
        <template #actions>
          <Button @click="$emit('confirm')">
            {{ t('common.continue') }}
          </Button>
        </template>
      </Notice>
      <Notice v-if="pause" warning :title="pause.title">
        {{ pause.text }}
        <template #actions>
          <Button v-if="pause.action === 'review'" :loading="working" @click="$emit('review')">
            {{ t('sync.lookAtEntries') }}
          </Button>
          <Button v-else-if="pause.action === 'allow'" @click="$emit('allow')">
            {{ t('sync.allow') }}
          </Button>
          <Button v-else-if="pause.action === 'signIn'" :loading="sync.isBusy" @click="$emit('signIn')">
            {{ t('sync.signIn') }}
          </Button>
          <Button v-else-if="pause.action === 'join'" @click="$emit('join')">
            {{ t('sync.joinAsNew') }}
          </Button>
          <Button v-else-if="pause.action === 'manage'" @click="$emit('manage')">
            {{ t('vaults.manage') }}
          </Button>
          <Button v-else-if="pause.action === 'follow'" @click="$emit('move', true)">
            {{ t('sync.typeUpdateCode') }}
          </Button>
          <Button v-else-if="pause.action === 'fix'" @click="$emit('move', false)">
            {{ t('sync.changeAccess') }}
          </Button>
          <Button v-if="!pause.action || ['fix', 'manage'].includes(pause.action)" :kind="pause.action ? 'quiet' : 'main'" :loading="sync.isBusy" @click="$emit('now')">
            {{ t('common.tryAgain') }}
          </Button>
        </template>
      </Notice>
      <Notice v-else-if="unread.length" warning :title="t('sync.partly')">
        {{ t('sync.partlyText', { names: listText(unread) }) }}
      </Notice>
      <Notice v-if="sync.device.isTaken && !readOnly" warning :title="sameName(sync.device.name).title">
        {{ sameName(sync.device.name).text }}
        <template #actions>
          <Button @click="isRenaming = true">
            {{ t('sync.renameDevice') }}
          </Button>
          <Button v-if="!pause" kind="quiet" @click="$emit('devices')">
            {{ t('sync.lookAtDevices') }}
          </Button>
        </template>
      </Notice>
      <Notice v-for="{ type, ids, title, text } in notes" :key="type" :warning="type !== 'back' && type !== 'lost'" :title="title">
        {{ text }}
        <template #actions>
          <Button v-if="type === 'removedChanged'" kind="quiet" @click="$emit('trust', ids)">
            {{ t('sync.takeOver') }}
          </Button>
          <Button kind="quiet" :aria-label="t('sync.gotItAbout', { title })" @click="$emit('dismiss', type)">
            {{ t('common.gotIt') }}
          </Button>
        </template>
      </Notice>
      <Notice v-if="sync.old && !readOnly" :title="waiting.length ? t('sync.movingTitle') : t('sync.movedTitle')">
        <template v-if="waiting.length">
          {{ t('sync.moving', { vault, old: whereText(sync.old), names: listText(waiting) }) }}
        </template>
        <template v-else>
          {{ t('sync.moved', { vault, old: whereText(sync.old) }) }}
        </template>
        <template #actions>
          <Button v-if="waiting.length" @click="$emit('updateCodes')">
            {{ t('sync.updateCodes') }}
          </Button>
          <Button v-else :loading="working" @click="$emit('leaveOld', true)">
            {{ t('sync.deleteOld') }}
          </Button>
          <Button v-if="!waiting.length" kind="quiet" :disabled="working" @click="$emit('leaveOld', false)">
            {{ t('sync.leaveOld') }}
          </Button>
        </template>
      </Notice>
      <ul class="grid gap-3">
        <li class="border-b pb-3">
          <p class="text-small text-muted-foreground">
            {{ sync.type === 'server' ? t('sync.server') : cloudOf(sync.type)?.name ?? t('sync.s3Storage') }}
          </p>
          <p class="font-650 wrap-anywhere">
            {{ cloudOf(sync.type) ? sync.account || t('sync.unnamedAccount') : sync.address }}
          </p>
        </li>
        <li v-if="!readOnly" class="flex flex-wrap items-center justify-between gap-3 border-b pb-3">
          <div class="min-w-35 flex-1">
            <p class="text-small text-muted-foreground">
              {{ t('sync.thisDevice') }}
            </p>
            <p class="wrap-anywhere">
              {{ sync.device.name || t('entry.noName') }}
            </p>
          </div>
          <Button kind="quiet" :aria-label="t('sync.renameDevice')" @click="isRenaming = true">
            {{ t('common.rename') }}
          </Button>
        </li>
        <li v-if="!pause && !asksForAccess" class="flex flex-wrap items-center justify-between gap-3 border-b pb-3">
          <div class="min-w-35 flex-1">
            <p class="text-small text-muted-foreground">
              {{ t('sync.state') }}
            </p>
            <p>{{ syncText({ ...sync, at: null }, now).text }}</p>
            <p v-if="sync.state.type === 'offline'" class="text-small text-muted-foreground">
              {{ offlineText(sync.state, sync.type, now) }}
            </p>
          </div>
          <Button kind="quiet" :loading="sync.isBusy" @click="$emit('now')">
            {{ t('sync.now') }}
          </Button>
        </li>
        <li class="border-b pb-3">
          <p class="text-small text-muted-foreground">
            {{ t('sync.last') }}
          </p>
          <p>{{ lastSyncText(sync.at, now) }}</p>
        </li>
      </ul>
      <div class="flex flex-wrap gap-2.5">
        <Button v-if="!pause && !readOnly" kind="quiet" @click="$emit('addDevice')">
          {{ t('sync.add') }}
        </Button>
        <Button v-if="!pause && !readOnly" kind="quiet" @click="$emit('devices')">
          {{ t('sync.devices') }}
        </Button>
        <Button v-if="canMove && !readOnly" kind="link" @click="$emit('move', false)">
          {{ t('sync.move') }}
        </Button>
        <Button kind="link" @click="$emit('stop')">
          {{ t('sync.stop') }}
        </Button>
      </div>
      <p class="text-small text-muted-foreground">
        {{ t('sync.about') }}
      </p>
      <RenameDialog
        v-model:open="isRenaming"
        :title="t('sync.renameDevice')"
        :label="t('common.deviceName')"
        :name="sync.device.name"
        :working="renaming"
        :problem="problem"
        @rename="name => $emit('rename', name)"
      />
    </template>
  </div>
</template>
