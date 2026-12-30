<script setup lang="ts">
import type { EntryView, Shown, VersionsView } from '@local/ui'
import type { EntryType, HistoryField } from '@y3p/core'
import type { ReadOnlyPreview } from '../../useBackup'
import { t } from '@local/locales'
import { Button, EarlierVersions, EntryDetail, EntryList, entryName, kindsTitle, Notice, toast } from '@local/ui'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { copy as copyText } from '../../clipboard'

/**
 * A backup that only a newer version understands, or that is too full for another device. It can be read, one secret
 * at a time, and a full one can be copied into a new vault.
 */
const { preview } = defineProps<{ preview: ReadOnlyPreview }>()
defineEmits<{ copyAll: [], close: [] }>()

const types: EntryType[] = ['code', 'password', 'token']
const inUse = computed(() => preview.entries.filter(({ inTrashSince }) => inTrashSince === null))
const trash = computed(() => preview.entries.filter(({ inTrashSince }) => inTrashSince !== null))
const count = (type: EntryType) => inUse.value.filter(({ kind }) => kind === type).length
const kind = ref<EntryType | 'trash'>(types.find(count) ?? 'code')
const query = ref('')
const id = ref<string | null>(null)
const entry = computed((): EntryView | null => preview.entries.find(entry => entry.id === id.value) ?? null)

const secret = ref<Shown | null>(null)
const notes = ref<string | null>(null)
const code = ref<Shown | null>(null)
type What = 'secret' | 'notes' | 'code'
const timers: Partial<Record<What, ReturnType<typeof setTimeout>>> = {}
function hide(what: What) {
  clearTimeout(timers[what])
  if (what === 'notes')
    notes.value = null
  else if (what === 'code')
    code.value = null
  else
    secret.value = null
}
function hideAll() {
  hide('secret')
  hide('notes')
  hide('code')
}
watch(id, hideAll, { flush: 'sync' })
onBeforeUnmount(hideAll)

function fetchValue({ id, kind }: EntryView, what?: What) {
  return preview.show(id, kind === 'code' || what === 'code'
    ? undefined
    : kind!)
}

const failed = () => toast(t('backup.notDone'))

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
    const found = await preview.versions(now)
    if (id.value === now)
      versions.value = found
  }
  catch {
    failed()
  }
}
async function showVersion(field: HistoryField, one: string) {
  const now = id.value!
  try {
    const { text } = await preview.version(now, field, one)
    if (id.value === now && versions.value && !preview.signal.aborted)
      version.value = { field, id: one, text }
  }
  catch {
    failed()
  }
}
function copyVersion(field: HistoryField, one: string) {
  return copyOut(preview.version(id.value!, field, one).then(({ text }) => text))
}

async function show(what: What, from = entry.value!) {
  try {
    const value = what === 'notes'
      ? await preview.show(from.id, 'notes')
      : await fetchValue(from, what)
    if (preview.signal.aborted || id.value !== from.id)
      return
    if (what === 'notes') {
      notes.value = 'text' in value
        ? value.text
        : null
      return
    }
    const place = what === 'code'
      ? code
      : secret
    place.value = value
    clearTimeout(timers[what])
    // The next code, as long as it is shown
    if ('code' in value)
      timers[what] = setTimeout(show, Math.max(0, value.until - Date.now()), what, from)
  }
  catch {
    if (!preview.signal.aborted)
      failed()
  }
}
async function copyOut(text: Promise<string>) {
  const isCopied = await copyText(text)
  try {
    await text
    toast(isCopied
      ? t('backup.copied')
      : t('backup.notCopied'))
  }
  catch {
    failed()
  }
}
function copy(what?: 'code') {
  return copyOut(fetchValue(entry.value!, what).then(value => 'code' in value
    ? value.code
    : value.text))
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
        :shown="secret"
        :notes="notes"
        :code="code"
        read-only
        @copy="copy"
        @show="what => show(what)"
        @hide="hide"
        @versions="openVersions"
      />
    </div>
  </main>
</template>
