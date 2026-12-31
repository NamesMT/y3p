<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { ImportParts, ImportRow } from '../model'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import Sheet from '../lib/Sheet.vue'
import { speak } from '../lib/speak'
import { sentences } from '../lib/texts'
import { Button, Notice } from '../parts'
import MissingParts from './MissingParts.vue'
import { hasOthers, kindText, missingParts, nameOf, statusText, withoutText } from './texts'
import UnreadColumns from './UnreadColumns.vue'

/** After saving. It speaks of deleting the old file only when a backup has the new codes. */
const { rows, added, parts, backedUp, unread = [] } = defineProps<{
  into: string
  rows: readonly ImportRow[]
  /** The `index` of each row that is saved now */
  added: readonly number[]
  parts?: ImportParts | null
  /** Whether an export that the saved kit opens has all of them */
  backedUp: boolean
  /** Columns or lists of the file that y3p does not read */
  unread?: readonly string[]
}>()
const emit = defineEmits<{ export: [], open: [kind: EntryType], scan: [] }>()

const SHOWN = 5
const texts = computed(() => hasOthers(rows)
  ? {
      added: 'import.addedEntries',
      backUp: 'import.backUpEntries',
      check: 'import.checkPasswords',
      cleanUp: 'import.cleanUpPasswords',
      cleanUpLater: 'import.cleanUpPasswordsLater',
    } as const
  : {
      added: 'import.addedTitle',
      backUp: 'import.backUpAbout',
      check: 'import.check',
      cleanUp: 'import.cleanUp',
      cleanUpLater: 'import.cleanUpLater',
    } as const)
const isAdded = computed(() => new Set(added))
const opens = computed(() => {
  const kinds = new Set(rows.filter(({ index }) => isAdded.value.has(index)).map(({ kind = 'code' }) => kind))
  return (['password', 'code', 'token'] as const).find(kind => kinds.has(kind)) ?? 'code'
})
const openTexts = {
  code: 'import.openCodes',
  password: 'import.openPasswords',
  token: 'import.openTokens',
} as const
/** What the file has of an entry and the vault does not, also if the entry was there before */
function lostOf(row: ImportRow): string {
  const isHere = isAdded.value.has(row.index)
  return isHere || row.already === 'same' || row.already === 'repeated'
    ? withoutText(row, isHere)
    : ''
}
function statusOf(row: ImportRow): string {
  if (isAdded.value.has(row.index))
    return ''
  return !row.trashed && !row.archived && (row.already === 'no' || row.already === 'sameName')
    ? t('import.youLeftOut')
    : statusText(row)
}
const left = computed(() => rows.flatMap((row) => {
  const why = [
    statusOf(row),
    lostOf(row),
  ].filter(Boolean).join(' · ')
  return why
    ? [
        {
          index: row.index,
          name: nameOf(row),
          kind: hasOthers(rows) && kindText(row),
          account: row.account,
          why,
        },
      ]
    : []
}))
/** Whether the old file or the pictures may be the only copy of something */
const isPartial = computed(() => !!(parts && missingParts(parts)) || unread.length > 0 || rows.some(row => lostOf(row)
  || (!isAdded.value.has(row.index) && (row.differs.length || (row.already !== 'same' && row.already !== 'repeated')))))
const showsAll = ref(false)
const shown = computed(() => showsAll.value
  ? left.value
  : left.value.slice(0, SHOWN))

watch(() => backedUp, now => now && speak(t('backup.saved')))
</script>

<template>
  <Sheet :title="added.length ? t(texts.added, { number: added.length }) : t('import.nothingAdded')" :context="`${into} · ${t('import.complete')}`">
    <section v-if="left.length" id="left" class="grid gap-1.5">
      <h2 class="font-650">
        {{ t('import.leftTitle') }}
      </h2>
      <ul class="grid gap-1.5">
        <li v-for="{ index, name, kind, account, why } in shown" :key="index">
          <bdi class="font-semibold">{{ name }}</bdi>
          <span class="block text-small text-muted-foreground"><template v-if="kind">{{ kind }} · </template><template v-if="account"><bdi>{{ account }}</bdi> · </template>{{ why }}</span>
        </li>
      </ul>
      <Button v-if="left.length > SHOWN" kind="link" class="justify-self-start" @click="showsAll = !showsAll">
        {{ showsAll ? t('import.showFewer') : t('import.showAll', { number: left.length }) }}
      </Button>
      <p>{{ t('import.keepOther') }}</p>
    </section>
    <MissingParts :parts="parts" @scan="emit('scan')" />
    <UnreadColumns :columns="unread" />
    <Notice v-if="!backedUp && added.length" id="backup" :title="t('import.backUpTitle')">
      {{ t(texts.backUp) }}
      <template #actions>
        <Button @click="emit('export')">
          {{ t('common.exportBackup') }}
        </Button>
      </template>
    </Notice>
    <Notice v-else-if="added.length" id="cleanup" :title="t('backup.saved')">
      {{ sentences(t(texts.check), t(isPartial ? texts.cleanUpLater : texts.cleanUp)) }}
    </Notice>
    <div>
      <Button :kind="!backedUp && added.length ? 'quiet' : 'main'" data-back @click="emit('open', opens)">
        {{ t(openTexts[opens]) }}
      </Button>
    </div>
  </Sheet>
</template>
