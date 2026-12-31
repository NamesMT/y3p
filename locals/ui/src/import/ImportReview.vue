<script setup lang="ts">
import type { ImportParts, ImportRow, ImportSource, Problem as ProblemView } from '../model'
import { t } from '@local/locales'
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { speak } from '../lib/speak'
import { isolated, listText } from '../lib/texts'
import { Button, Checkbox, Field, Notice, SecretInput } from '../parts'
import MissingParts from './MissingParts.vue'
import { hasOthers, kindText, nameOf, sourceName, statusText, withoutText } from './texts'
import UnreadColumns from './UnreadColumns.vue'

/** What was read, before anything is saved. */
const { rows, locked = 0, problem } = defineProps<{
  into: string
  source: ImportSource
  rows: readonly ImportRow[]
  parts?: ImportParts | null
  /** Columns or lists of the file that y3p does not read */
  unread?: readonly string[]
  /** How many entries may need another password than the one that opened the file */
  locked?: number
  /** The other password is being tried. */
  trying?: boolean
  /** It opened nothing. */
  wrong?: boolean
  saving?: boolean
  /** Why nothing was saved. `null` before each new try. */
  problem?: ProblemView | null
}>()
const emit = defineEmits<{
  /** The `index` of each chosen row */
  import: [chosen: number[]]
  /** Brings back the entry in the trash that this row is the same as. */
  restore: [index: number]
  password: [password: string]
  /** The `index` of each chosen row too: the list after the scan starts anew, so `chosen` of its rows must come from this. */
  scan: [chosen: number[]]
  cancel: []
}>()

/** Only what the user changed: another password can bring new rows. */
const changed = reactive(new Map<number, boolean>())
const offered = computed(() => rows.filter(({ already }) => already !== 'invalid'))
const refused = computed(() => rows.filter(({ already }) => already === 'invalid'))
const chosen = computed(() => offered.value
  .filter(({ index, chosen }) => changed.get(index) ?? chosen)
  .map(({ index }) => index))
const isChosen = computed(() => new Set(chosen.value))
/** For when the app shows something else and comes back */
defineExpose({ chosen })

function describe(row: ImportRow): string {
  return [
    hasOthers(offered.value) && kindText(row),
    row.account && isolated(row.account),
    row.websites.map(isolated).join(', '),
    statusText(row),
    withoutText(row, false),
  ].filter(Boolean).join(' · ')
}

/** The buttons, and why nothing was saved. They stay at the bottom of the window, unless they take more than half of it. */
const bar = useTemplateRef('bar')
const barHeight = ref(0)
const isSticky = ref(true)
function measure(): void {
  barHeight.value = bar.value!.offsetHeight
  isSticky.value = barHeight.value <= innerHeight / 2
}
const observer = new ResizeObserver(measure)
onMounted(() => {
  observer.observe(bar.value!)
  window.addEventListener('resize', measure)
})
onUnmounted(() => {
  observer.disconnect()
  window.removeEventListener('resize', measure)
})

watch(() => problem, async (now) => {
  if (!now)
    return
  // At first the title is what must be seen.
  if (!bar.value)
    return
  await nextTick()
  if (bar.value)
    measure()
  await nextTick()
  // It may be at the end of a long list now.
  bar.value?.scrollIntoView({ block: 'nearest' })
}, { immediate: true })

const password = ref('')
const sheet = useTemplateRef('sheet')
watch(() => locked, async (now, before) => {
  if (now >= before)
    return
  password.value = ''
  speak(t('import.openedMore', { number: before - now }))
  await nextTick()
  if (document.activeElement === document.body)
    sheet.value!.focus()
})

const list = useTemplateRef('list')
watch(() => rows, async (now, before) => {
  const inTrash = new Set(before.filter(row => row.inTrash).map(({ index }) => index))
  const restored = now.filter(row => row.already === 'same' && !row.inTrash && inTrash.has(row.index))
  if (!restored.length)
    return
  speak(t('import.restored', {
    number: restored.length,
    names: listText(restored.map(nameOf)),
  }))
  await nextTick()
  // Its button is gone.
  if (document.activeElement === document.body)
    list.value!.querySelector<HTMLElement>(`[data-index="${restored[0]!.index}"] [role=checkbox]`)!.focus()
})
</script>

<template>
  <Sheet ref="sheet" :title="rows.length ? t('import.reviewTitle', { number: rows.length, vault: into }) : t('import.nothingToImport')" :context="`${sourceName(source)} · ${into}`">
    <!-- What gets the focus must not lie behind the bar at the bottom. -->
    <div class="grid grid-cols-1 gap-4 [&_:is(button,input)]:scroll-mb-$bar" :style="{ '--bar': `${barHeight + 8}px` }">
      <p>
        <template v-if="parts">
          {{ t('import.scanned', { number: parts.scanned.length, count: String(parts.count) }) }}
        </template>
        {{ rows.length ? t('import.nothingSaved') : t('import.noEntries') }}
      </p>
      <MissingParts :parts="parts" @scan="emit('scan', chosen)" />
      <ul v-if="offered.length" id="offered" ref="list">
        <li v-for="row in offered" :key="row.index" :data-index="row.index" class="flex flex-wrap items-center gap-x-3 border-b py-3 look-compact:py-1.5 [contain-intrinsic-block-size:auto_65px] [content-visibility:auto]">
          <Checkbox
            class="min-w-0 flex-1 basis-50"
            :label="nameOf(row)"
            :hint="describe(row)"
            :model-value="isChosen.has(row.index)"
            @update:model-value="is => changed.set(row.index, is)"
          />
          <Button v-if="row.already === 'same' && row.inTrash" kind="link" :aria-label="t('import.restore', { name: nameOf(row) })" @click="emit('restore', row.index)">
            {{ t('trash.restore') }}
          </Button>
        </li>
      </ul>
      <Notice v-if="refused.length" id="refused" warning :title="t('import.refusedTitle', { number: refused.length })">
        <ul>
          <li v-for="row in refused" :key="row.index">
            <bdi>{{ nameOf(row) }}</bdi> · <template v-if="row.account">
              <bdi>{{ row.account }}</bdi> ·
            </template> {{ statusText(row) }}
          </li>
        </ul>
      </Notice>
      <UnreadColumns :columns="unread" />
      <Notice v-if="locked" :title="t('import.lockedTitle', { number: locked })">
        {{ t('import.lockedAbout') }}
        <template #actions>
          <form class="w-full flex flex-wrap items-end gap-2.5" @submit.prevent="emit('password', password)">
            <Field id="other-password" :label="t('import.otherPassword')" class="flex-1 basis-50 text-foreground" :error="wrong && !trying ? t('import.openedNoMore') : undefined">
              <SecretInput v-model="password" />
            </Field>
            <Button type="submit" kind="quiet" :loading="trying" :disabled="!password">
              {{ t('import.tryIt') }}
            </Button>
          </form>
        </template>
      </Notice>
    </div>
    <div ref="bar" class="bottom-0 grid gap-3 bg-background py-3 shadow-[0_-8px_8px_var(--background)]" :class="isSticky && 'sticky'">
      <Problem :title="t('import.notImported')" :text="problem?.text" />
      <div class="flex flex-wrap items-center gap-2.5">
        <Button v-if="offered.length" id="import" :loading="saving" :disabled="!chosen.length" @click="emit('import', chosen)">
          {{ chosen.length ? t(hasOthers(offered) ? 'import.importEntries' : 'import.importCodes', { number: chosen.length }) : t('import.nothingChosen') }}
        </Button>
        <Button kind="quiet" :disabled="saving" data-back @click="emit('cancel')">
          {{ offered.length ? t('common.cancel') : t('common.close') }}
        </Button>
      </div>
    </div>
  </Sheet>
</template>
