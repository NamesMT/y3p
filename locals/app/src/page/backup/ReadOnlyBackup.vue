<script setup lang="ts">
import type { EntryView, RecoveryCodeView, Shown, VersionsView } from '@local/ui'
import type { EntryType, HistoryField } from '@y3p/core'
import type { ReadOnlyPreview } from '../../useBackup'
import type { Locked } from '../../useLocked'
import { t } from '@local/locales'
import { Button, EarlierVersions, EntryDetail, EntryList, entryName, kindsTitle, Notice, toast, unreadableText } from '@local/ui'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { copy as copyText } from '../../clipboard'
import { useCompanions } from '../../site-passkeys/useCompanions'
import { codeOf } from '../../vault/protocol'

/**
 * A backup that only a newer version understands, or that is too full for another device. It can be read, one secret
 * at a time, and a full one can be copied into a new vault.
 */
const { preview, kit, locked } = defineProps<{ preview: ReadOnlyPreview, kit: 'normal' | 'strict', locked: Locked }>()
defineEmits<{ copyAll: [], close: [] }>()

const types: EntryType[] = ['code', 'password', 'token']
const inUse = computed(() => preview.entries.filter(({ inTrashSince }) => inTrashSince === null))
const trash = computed(() => preview.entries.filter(({ inTrashSince }) => inTrashSince !== null))
const count = (type: EntryType) => inUse.value.filter(({ kind }) => kind === type).length
const kind = ref<EntryType | 'trash'>(types.find(count) ?? 'code')
const query = ref('')
const id = ref<string | null>(null)
const entry = computed((): EntryView | null => preview.entries.find(entry => entry.id === id.value) ?? null)

const companions = useCompanions(inUse, computed(() => entry.value?.inTrashSince === null
  ? entry.value
  : null))

const secret = ref<Shown | null>(null)
const notes = ref<string | null>(null)
const code = ref<Shown | null>(null)
const recoveryCodes = ref<RecoveryCodeView[] | null>(null)
type What = 'secret' | 'notes' | 'code' | 'recoveryCodes'
const timers: Partial<Record<What, ReturnType<typeof setTimeout>>> = {}
function hide(what: What) {
  clearTimeout(timers[what])
  if (what === 'notes')
    notes.value = null
  else if (what === 'code')
    code.value = null
  else if (what === 'recoveryCodes')
    recoveryCodes.value = null
  else
    secret.value = null
}
function hideAll() {
  hide('secret')
  hide('notes')
  hide('code')
  hide('recoveryCodes')
}
watch(id, hideAll, { flush: 'sync' })
onBeforeUnmount(hideAll)

/** Asks for the kit if the entry has the extra lock. */
function withLock<T>(run: () => Promise<T>): Promise<T> {
  return locked.withBackup(preview, kit, id.value, run)
}
function fetchValue({ id, kind }: EntryView, what?: What) {
  return withLock(() => preview.show(id, kind === 'code' || what === 'code'
    ? undefined
    : kind!))
}

function failed(error?: unknown, field?: HistoryField) {
  const code = codeOf(error)
  if (code === 'Damaged' && field)
    toast(unreadableText(field, entry.value?.name ?? '').title)
  else if (code !== 'GivenUp')
    toast(t('backup.notDone'))
}

const versions = ref<VersionsView[] | null>(null)
const version = ref<{ field: HistoryField, id: string, text: string } | null>(null)
function closeVersions() {
  versions.value = null
  version.value = null
}
watch(id, closeVersions, { flush: 'sync' })
async function openVersions() {
  const now = id.value!
  try {
    const found = await withLock(() => preview.versions(now))
    if (id.value === now)
      versions.value = found
  }
  catch (error) {
    failed(error)
  }
}
async function showVersion(field: HistoryField, one: string) {
  const now = id.value!
  try {
    const { text } = await withLock(() => preview.version(now, field, one))
    if (id.value === now && versions.value && !preview.signal.aborted)
      version.value = { field, id: one, text }
  }
  catch (error) {
    failed(error)
  }
}
function copyVersion(field: HistoryField, one: string) {
  const now = id.value!
  return copyOut(withLock(() => preview.version(now, field, one)).then(({ text }) => text), field)
}

async function show(what: What, from = entry.value!) {
  try {
    const value = what === 'notes' || what === 'recoveryCodes'
      ? await withLock(() => preview.show(from.id, fieldOf(from, what)))
      : await fetchValue(from, what)
    if (preview.signal.aborted || id.value !== from.id)
      return
    if (what === 'notes') {
      notes.value = 'text' in value
        ? value.text
        : null
      return
    }
    if (what === 'recoveryCodes') {
      recoveryCodes.value = 'codes' in value
        ? value.codes ?? []
        : null
      return
    }
    const place = what === 'code'
      ? code
      : secret
    place.value = value
    clearTimeout(timers[what])
    // The next code, as long as it is shown
    if ('code' in value) {
      const next = from.sealed.includes('otp')
        ? () => hide(what)
        : () => show(what, from)
      timers[what] = setTimeout(next, Math.max(0, value.until - Date.now()))
    }
  }
  catch (error) {
    if (!preview.signal.aborted)
      failed(error, fieldOf(from, what))
  }
}
function fieldOf({ kind }: EntryView, what?: What): HistoryField {
  if (what === 'recoveryCodes')
    return 'siteRecoveryCodes'
  return what === 'notes'
    ? what
    : kind === 'code' || what === 'code'
      ? 'otp'
      : kind!
}
async function copyOut(text: string | Promise<string>, field: HistoryField) {
  const isCopied = await copyText(text)
  try {
    await text
    toast(isCopied
      ? t('backup.copied')
      : t('backup.notCopied'))
  }
  catch (error) {
    failed(error, field)
  }
}
function copy(what?: 'code') {
  return copyOut(fetchValue(entry.value!, what).then(value => 'code' in value
    ? value.code
    : value.text), fieldOf(entry.value!, what))
}
function choose(type: EntryType | 'trash') {
  kind.value = type
  id.value = null
  query.value = ''
}
</script>

<template>
  <main class="flex flex-col md:h-dvh">
    <header class="grid gap-3 border-b px-5 pb-3.5 pt-[calc(14px+env(safe-area-inset-top))]" :class="entry && 'max-md:hidden'">
      <h1 class="text-title font-650 leading-tight wrap-anywhere">
        {{ t('backup.readOnlyTitle', { vault: preview.vault }) }}
      </h1>
      <Notice warning :title="preview.why === 'full' ? t('backup.full') : t('backup.readOnly')">
        {{ preview.why === 'full' ? t('backup.fullAbout') : t('backup.readOnlyAbout') }}
        <template #actions>
          <Button v-if="preview.why === 'full'" @click="$emit('copyAll')">
            {{ t('keys.copyAll') }}
          </Button>
          <Button kind="quiet" data-back @click="$emit('close')">
            {{ t('backup.closeIt') }}
          </Button>
        </template>
      </Notice>
      <nav :aria-label="t('backup.entries')" class="flex flex-wrap gap-2.5">
        <Button v-for="type in types" :key="type" :kind="type === kind ? 'main' : 'quiet'" :aria-current="type === kind" @click="choose(type)">
          {{ kindsTitle(type) }} {{ count(type) }}
        </Button>
        <Button v-if="trash.length" :kind="kind === 'trash' ? 'main' : 'quiet'" :aria-current="kind === 'trash'" @click="choose('trash')">
          {{ t('trash.title') }} {{ trash.length }}
        </Button>
      </nav>
    </header>
    <div class="grid min-h-0 flex-1 max-md:content-start md:grid-cols-2">
      <section :aria-label="t('backup.entries')" class="min-h-0 min-w-0 flex flex-col md:border-r" :class="entry && 'max-md:hidden'">
        <ul v-if="kind === 'trash'" class="grid gap-2.5 overflow-y-auto p-5">
          <li v-for="one in trash" :key="one.id">
            <Button kind="link" :aria-current="one.id === id" @click="id = one.id">
              {{ [entryName(one), one.account].filter(Boolean).join(' · ') }}
            </Button>
          </li>
        </ul>
        <EntryList v-else v-model:query="query" :entries="preview.entries" :kind="kind" :opened="id" @open="chosen => id = chosen">
          <template #empty>
            <p class="p-5 text-muted-foreground">
              {{ t('backup.noneOfKind') }}
            </p>
          </template>
        </EntryList>
      </section>
      <!-- On a narrow page, an entry has the screen. -->
      <div v-if="entry && !versions" class="border-b px-1.5 pt-[env(safe-area-inset-top)] md:hidden">
        <Button kind="link" data-back @click="id = null">
          {{ t('common.back') }}
        </Button>
      </div>
      <EarlierVersions
        v-if="entry && versions"
        :entry="entry"
        :fields="versions"
        :shown="version"
        read-only
        @show="showVersion"
        @hide="version = null"
        @copy="copyVersion"
        @close="closeVersions"
      />
      <EntryDetail
        v-else-if="entry"
        :key="entry.id"
        :entry="entry"
        :companions="companions"
        :shown="secret"
        :notes="notes"
        :code="code"
        :recovery-codes="recoveryCodes"
        read-only
        @open="other => id = other.id"
        @copy="copy"
        @copy-recovery-code="text => copyOut(text, 'siteRecoveryCodes')"
        @show="what => show(what)"
        @hide="hide"
        @versions="openVersions"
      />
    </div>
  </main>
</template>
