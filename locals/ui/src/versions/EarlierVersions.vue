<script setup lang="ts">
import type { HistoryField } from '@y3p/core'
import type { EntryView, Problem, ShownVersion, VersionsView, VersionView } from '../model'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import { dateText, isolated } from '../lib/texts'
import LockedValue from '../locked/LockedValue.vue'
import { AlertAction, AlertDialog, Button, Notice } from '../parts'
import EraseQuestion from '../trash/EraseQuestion.vue'
import { useHiding } from '../vault/hiding'
import Pane from '../vault/Pane.vue'
import { algorithmNames, secretName } from '../vault/texts'

/**
 * All versions of the secrets of an entry, the newest first. The app fetches one when `show` asks for it, and
 * drops it at `hide`.
 */
const { entry, fields, shown = null } = defineProps<{
  entry: EntryView
  fields: VersionsView[]
  shown?: ShownVersion | null
  readOnly?: boolean
  /** `fields` are not known yet. */
  loading?: boolean
  /** Something is being saved. */
  saving?: boolean
  problem?: Problem | null
  /** Why `fields` could not be read, or read again. */
  unread?: Problem | null
}>()
const emit = defineEmits<{
  show: [field: HistoryField, id: string]
  hide: []
  copy: [field: HistoryField, id: string]
  /**
   * Writes this version again as the newest one. For the current one, it only ends the conflict. `lost`: the
   * versions that go for good with it. The user has agreed to that.
   */
  choose: [field: HistoryField, id: string, lost: string[]]
  /** Clears every version that was replaced. Those of an open conflict stay. */
  clear: [field: HistoryField, alsoCopies: boolean]
  /** After `unread` */
  retry: []
  close: []
}>()

useHiding(() => shown
  ? `${shown.field} ${shown.id}`
  : undefined, () => emit('hide'))
const isShown = (field: HistoryField, id: string) => shown?.field === field && shown.id === id

const filled = computed(() => fields.filter(({ versions }) => versions.length))
const replaced = (versions: VersionView[]) => versions.filter(({ current, conflicting }) => !current && !conflicting).length
const hasConflict = (versions: VersionView[]) => versions.some(({ conflicting }) => conflicting)

function whenOf({ at, device }: VersionView) {
  return [
    at === null
      ? t('field.noDate')
      : dateText(at),
    device,
  ].filter(Boolean).join(' · ')
}
function passkeyText({ rpId, userName, displayName }: NonNullable<VersionView['sitePasskey']>) {
  return [
    isolated(rpId),
    isolated(userName || displayName || t('sync.unnamedAccount')),
  ].join(' · ')
}
function nameOf(field: HistoryField, version: VersionView) {
  if (field === 'sitePasskey') {
    return [
      secretName(field),
      version.sitePasskey && passkeyText(version.sitePasskey),
      whenOf(version),
    ].filter(Boolean).join(' · ')
  }
  return t('versions.which', {
    field,
    when: whenOf(version),
  })
}

function nameOfChoice({ current, conflicting }: VersionView) {
  return current
    ? t('versions.keepNewest')
    : conflicting
      ? t('versions.useThis')
      : t('common.bringBack')
}

// Choosing one writes it again, and only so many are kept.

const choosing = ref<{ field: HistoryField, version: VersionView } | null>(null)
const asksToLose = ref(false)
const lostWith = (field: HistoryField, id: string) => fields.find(group => group.field === field)?.versions.filter(version => version.goesNext && version.id !== id) ?? []
const lost = computed(() => choosing.value
  ? lostWith(choosing.value.field, choosing.value.version.id)
  : [])
function choose(field: HistoryField, version: VersionView) {
  if (lostWith(field, version.id).length) {
    choosing.value = { field, version }
    asksToLose.value = true
  }
  else {
    emit('choose', field, version.id, [])
  }
}
function chooseAnyway() {
  const { field, version } = choosing.value!
  emit('choose', field, version.id, lost.value.map(({ id }) => id))
}

const clearing = ref<HistoryField>('password')
const asks = ref(false)
const cleared = computed(() => replaced(fields.find(({ field }) => field === clearing.value)?.versions ?? []))
function ask(field: HistoryField) {
  clearing.value = field
  asks.value = true
}
watch(cleared, (left) => {
  if (!left)
    asks.value = false
})
</script>

<template>
  <Pane :title="entry.name ? t('versions.title', { name: entry.name }) : t('versions.titleUnnamed')" pinned>
    <template #actions>
      <Button kind="quiet" data-focus data-back @click="$emit('close')">
        {{ t('common.close') }}
      </Button>
    </template>
    <Notice v-if="problem && !asks" warning :title="t('common.notSaved')">
      {{ problem.text }}
    </Notice>
    <Notice v-if="unread" warning :title="t('versions.unread')">
      {{ unread.text }}
      <template #actions>
        <Button kind="quiet" @click="$emit('retry')">
          {{ t('common.tryAgain') }}
        </Button>
      </template>
    </Notice>
    <p v-if="!filled.length && !loading && !problem && !unread" class="text-muted-foreground">
      {{ t('versions.none') }}
    </p>
    <section v-for="{ field, versions } in filled" :key="field" :aria-label="secretName(field)" class="grid gap-3">
      <h3 class="text-[calc(var(--text)+0.125rem)] font-650">
        {{ secretName(field) }}
      </h3>
      <Notice v-if="hasConflict(versions)" warning :title="t('versions.conflict')">
        {{ t('versions.conflictAbout') }}
      </Notice>
      <ul>
        <li v-for="version in versions" :key="version.id" class="flex flex-wrap items-center gap-x-3 gap-y-2 border-b py-3 look-compact:py-1.5">
          <div class="min-w-0 flex-1 basis-45">
            <b class="font-650">{{ whenOf(version) }}</b>
            <span v-if="version.current" class="text-small text-muted-foreground"> · {{ t('versions.inUse') }}</span>
            <ul v-if="isShown(field, version.id) && shown!.codes?.length">
              <li v-for="code in shown!.codes" :key="code.id" class="whitespace-pre-wrap wrap-anywhere">
                {{ code.text }}<span v-if="code.used" class="text-small text-muted-foreground"> · {{ t('entry.codeUsed') }}</span>
              </li>
            </ul>
            <p v-else-if="field !== 'sitePasskey' && isShown(field, version.id)" class="whitespace-pre-wrap wrap-anywhere">
              {{ shown!.text || t('field.empty') }}
            </p>
            <p v-else-if="version.unreadable" class="text-small text-warning">
              {{ t('locked.unreadableVersion') }}
            </p>
            <p v-else-if="version.locked">
              <LockedValue />
            </p>
            <p v-else-if="version.sitePasskey" class="wrap-anywhere">
              {{ passkeyText(version.sitePasskey) }}
            </p>
            <p v-else aria-hidden="true">
              ••••••••
            </p>
            <p v-if="version.otp" class="text-small text-muted-foreground">
              {{ algorithmNames[version.otp.algorithm] }} · {{ t('field.digits', { number: version.otp.digits }) }} · {{ t('field.seconds', { number: version.otp.period }) }}
            </p>
          </div>
          <div v-if="!version.unreadable" class="flex flex-wrap gap-2.5">
            <Button v-if="field !== 'sitePasskey'" kind="quiet" :aria-label="t(isShown(field, version.id) ? 'versions.hideOne' : 'versions.showOne', { which: nameOf(field, version) })" @click="isShown(field, version.id) ? $emit('hide') : $emit('show', field, version.id)">
              {{ isShown(field, version.id) ? t('common.hide') : t('common.show') }}
            </Button>
            <Button v-if="field !== 'sitePasskey'" kind="quiet" :aria-label="t('versions.copyOne', { which: nameOf(field, version) })" @click="$emit('copy', field, version.id)">
              {{ t('common.copy') }}
            </Button>
            <Button
              v-if="!readOnly && (!version.current || version.conflicting)"
              :kind="version.conflicting ? 'main' : 'quiet'"
              :loading="saving"
              :aria-label="`${nameOfChoice(version)}: ${nameOf(field, version)}`"
              @click="choose(field, version)"
            >
              {{ nameOfChoice(version) }}
            </Button>
          </div>
        </li>
      </ul>
      <div v-if="!readOnly && replaced(versions)">
        <Button kind="danger" :aria-label="t('versions.clearOf', { field: secretName(field) })" @click="ask(field)">
          {{ t('versions.clear') }}
        </Button>
      </div>
    </section>
    <AlertDialog
      v-if="choosing"
      v-model:open="asksToLose"
      :title="t('versions.loseTitle', { number: lost.length })"
      :description="t('versions.lose', { number: lost.length })"
      :cancel="t('common.goBack')"
    >
      <ul class="list-disc pl-5">
        <li v-for="version in lost" :key="version.id">
          {{ version.conflicting ? t('versions.inConflict', { when: whenOf(version) }) : whenOf(version) }}
        </li>
      </ul>
      <template #actions>
        <AlertAction kind="danger" @click="chooseAnyway">
          {{ nameOfChoice(choosing.version) }}
        </AlertAction>
      </template>
    </AlertDialog>
    <EraseQuestion
      v-model:open="asks"
      :title="t('versions.clearTitle', { number: cleared })"
      :description="entry.name ? t('versions.clearAbout', { field: secretName(clearing), name: entry.name }) : t('versions.clearAboutUnnamed', { field: secretName(clearing) })"
      :cancel="t('common.keepThem')"
      :action="t('versions.clearNow')"
      :erasing="saving"
      :problem="problem"
      @erase="alsoCopies => $emit('clear', clearing, alsoCopies)"
    />
  </Pane>
</template>
