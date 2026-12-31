<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { ShallowRef } from 'vue'
import type { CopyHow, EntryView, Outcome, Shown } from '../model'
import { t } from '@local/locales'
import { X } from '@lucide/vue'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, useId, useTemplateRef, watch } from 'vue'
import { speak } from '../lib/speak'
import { IconButton, Input } from '../parts'
import { isPasskeyOnly } from '../site-passkeys/entry'
import { arrange, find, sameNames } from './arrange'
import Countdown from './Countdown.vue'
import EntryRow from './EntryRow.vue'
import NoResults from './NoResults.vue'
import { kindsTitle, outcomeText } from './texts'

/**
 * The search field and one kind of entries below it. The focus stays in the field: the arrow keys choose a
 * row and Enter copies it. In the full page, rows are opened instead: see `opened`. It fills its place and
 * scrolls by itself.
 *
 * The slot `top` stands above the rows and scrolls with them. `empty` stands there when the vault has no
 * entry of this kind. `beside` is on the right of the search field.
 */
const { entries, kind, website, matching = [], shown, outcome = null, opened, hasPages } = defineProps<{
  /** Of all kinds, in any order */
  entries: readonly EntryView[]
  kind: EntryType
  /** The address of the page that is open, for "Fill on" */
  website?: string | null
  /** The ids of the entries that can be filled there */
  matching?: readonly string[]
  /** By id. Whoever fetched them takes them away again. */
  shown?: Readonly<Record<string, Shown>>
  outcome?: Outcome | null
  /** `copy` is for filling the page: only the names for a screen reader change here. */
  picks?: boolean
  /** The id of the entry that is being filled */
  filling?: string | null
  /**
   * The id of the entry that is shown beside the list, or `null`. With it, a click or a key opens a row and copies
   * nothing, no row has an eye, and the list does not take the focus when it appears.
   */
  opened?: string | null
  /**
   * For a narrow page, in place of `opened`: rows copy as in the popup, and each has a button that opens it. The list
   * does not take the focus either, which would bring up the keyboard of a phone.
   */
  hasPages?: boolean
}>()
const emit = defineEmits<{
  copy: [id: string, how?: CopyHow]
  show: [id: string]
  hide: [id: string]
  fill: [id: string]
  /** With `opened` or `hasPages`, and for a passkey with nothing to copy. */
  open: [id: string]
}>()
const query = defineModel<string>('query', { default: '' })

const list = useId()
const cellOf = (id: string) => `${list}-${id}`
const field = useTemplateRef<InstanceType<typeof Input>>('field')
const scroller = useTemplateRef('scroller')
const grid = useTemplateRef('grid')

const fillable = computed(() => new Set(matching))
const arranged = computed(() => arrange(entries, kind, fillable.value))
const shared = computed(() => sameNames(arranged.value))
const found = computed(() => find(arranged.value, query.value))

/** What is shown of each entry. Only what changes is drawn again: all codes can do that at once. */
const places = new Map<string, ShallowRef<Shown | undefined>>()
function placeOf(id: string) {
  const place = places.get(id) ?? shallowRef(shown?.[id])
  places.set(id, place)
  return place
}
watch(() => shown, shown => places.forEach((place, id) => place.value = shown?.[id]))

/** The other codes show their own time. */
const periods = computed(() => new Set(kind === 'code'
  ? found.value.flatMap(({ period }) => period ?? [])
  : []))

// The current row: what the user chose, or else the first one that matches the search or the
// website, or else the one that is open, if it is listed.
const opens = computed(() => opened !== undefined)
const chosen = ref<string | null>(null)
const current = computed(() => {
  if (found.value.some(({ id }) => id === chosen.value))
    return chosen.value
  const first = found.value[0]
  return first && (query.value.trim() || fillable.value.has(first.id))
    ? first.id
    : found.value.find(({ id }) => id === opened)?.id ?? null
})

// The first rows at once, and the others when these are on the screen, some in each frame.
const FIRST = 20
const drawn = ref(FIRST)
let frame = 0
function drawMore() {
  if (drawn.value < found.value.length) {
    drawn.value += 100
    frame = requestAnimationFrame(drawMore)
  }
}
/** From the frame after the next one: that one has the first rows. */
function drawRest() {
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(() => {
    frame = requestAnimationFrame(drawMore)
  })
}
watch(() => found.value.length, drawRest)

function focus() {
  (field.value!.$el as HTMLElement).focus()
}
onMounted(() => {
  drawRest()
  // Not after a click on a tab, whose keys go on from there
  if (!opens.value && !hasPages && document.activeElement === document.body)
    focus()
})
onBeforeUnmount(() => cancelAnimationFrame(frame))

watch([
  query,
  () => kind,
], () => {
  chosen.value = null
  drawn.value = FIRST
  drawRest()
  // Not there yet if a new entry ends the search at the start
  scroller.value?.scrollTo({ top: 0 })
})

/** Also to a row that is not drawn yet. */
async function scrollTo(id: string) {
  drawn.value = Math.max(drawn.value, found.value.findIndex(entry => entry.id === id) + 1)
  await nextTick()
  document.getElementById(cellOf(id))?.closest('[role=row]')?.scrollIntoView({ block: 'nearest' })
}

function move(by: 1 | -1) {
  if (!found.value.length)
    return
  const before = found.value.findIndex(({ id }) => id === current.value)
  const index = Math.max(0, Math.min(found.value.length - 1, before + by))
  chosen.value = found.value[index]!.id
  scrollTo(chosen.value)
  if (opens.value)
    open(chosen.value)
}

/** Not while a keyboard for another language puts a word together: these keys are its own then. */
function onSearchKey(event: KeyboardEvent) {
  if (event.isComposing)
    return
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    move(event.key === 'ArrowDown'
      ? 1
      : -1)
  }
  else if (event.key === 'Enter' && !event.repeat && current.value !== null) {
    // This may bring up a button with the focus, and the rest of the same key press would press it.
    event.preventDefault()
    const entry = found.value.find(entry => entry.id === current.value)
    if (opens.value || isPasskeyOnly(entry)) {
      open(current.value)
    }
    else {
      copy(current.value, event.ctrlKey || event.metaKey
        ? 'withCtrl'
        : undefined)
    }
  }
  else if (event.key === 'Escape' && query.value) {
    // Otherwise it would close the popup.
    event.preventDefault()
    query.value = ''
  }
}

/** From the buttons of a row to the eye of the next one */
async function onRowKey(event: KeyboardEvent) {
  if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp')
    return
  event.preventDefault()
  move(event.key === 'ArrowDown'
    ? 1
    : -1)
  await nextTick()
  grid.value?.querySelector<HTMLElement>('[data-current] [tabindex="0"]')?.focus()
}

function copy(id: string, how?: CopyHow) {
  chosen.value = id
  emit('copy', id, how)
}
function show(id: string) {
  chosen.value = id
  emit('show', id)
}
function hide(id: string) {
  chosen.value = id
  emit('hide', id)
}
function fill(id: string) {
  chosen.value = id
  emit('fill', id)
}
function open(id: string) {
  chosen.value = id
  emit('open', id)
}
function clear() {
  query.value = ''
  focus()
}

watch(() => outcome, async (outcome) => {
  if (!outcome)
    return
  speak(outcomeText(outcome, kind, Date.now()))
  // A new entry can stand anywhere, also outside of what was searched for before.
  if (outcome.type === 'saved') {
    if (!found.value.some(({ id }) => id === outcome.id)) {
      query.value = ''
      // The end of the search takes the chosen row away.
      await nextTick()
    }
    chosen.value = outcome.id
  }
  scrollTo(outcome.id)
}, { immediate: true })
// Something may come below the list, such as a question, and cover it.
let height = 0
const resizing = new ResizeObserver(([scroller]) => {
  const before = height
  height = scroller!.contentRect.height
  if (outcome && height < before)
    scrollTo(outcome.id)
})
onMounted(() => resizing.observe(scroller.value!))
onBeforeUnmount(() => resizing.disconnect())
watch(() => opened, (id) => {
  if (!id)
    return
  chosen.value = id
  scrollTo(id)
}, { immediate: true })
</script>

<!--
  A click on a row leaves the focus in the search field. `v-model` alone waits until a keyboard for another
  language has put a word together, so the field also has `@input`.
-->
<template>
  <div class="min-h-0 flex flex-1 flex-col">
    <div class="mx-edge mt-2 flex items-center gap-1">
      <div class="relative min-w-0 flex-1">
        <Input
          ref="field"
          v-model="query"
          type="search"
          :placeholder="t('entry.search', { kind })"
          :aria-label="t('entry.search', { kind })"
          :aria-controls="found.length ? list : undefined"
          :aria-activedescendant="current === null ? undefined : cellOf(current)"
          class="pl-3 pr-ctl [&::-webkit-search-cancel-button]:appearance-none"
          @input="query = ($event.target as HTMLInputElement).value"
          @keydown="onSearchKey"
        />
        <IconButton
          v-if="query"
          :label="t('entry.clearSearch')"
          tabindex="-1"
          class="absolute inset-y-0 right-0 my-auto [&_svg]:size-4!"
          @mousedown.prevent
          @click="clear"
        >
          <X />
        </IconButton>
      </div>
      <slot name="beside" />
    </div>
    <Countdown v-if="periods.has(30)" :mixed="periods.size > 1" class="px-edge pt-2.5 pb-1.5" />
    <div v-else class="h-2" />
    <div ref="scroller" tabindex="-1" class="min-h-0 flex-1 overflow-y-auto px-[calc(var(--edge)-8px)] pb-[calc(8px+env(safe-area-inset-bottom))]">
      <slot name="top" />
      <div
        v-if="found.length"
        :id="list"
        ref="grid"
        role="grid"
        :aria-label="kindsTitle(kind)"
        :aria-rowcount="found.length"
        @mousedown.prevent
        @keydown="onRowKey"
      >
        <EntryRow
          v-for="entry in found.slice(0, drawn)"
          :key="entry.id"
          :cell="cellOf(entry.id)"
          :entry="entry"
          :shown="placeOf(entry.id)"
          :current="entry.id === current"
          :opens="opens"
          :has-page="hasPages"
          :shares-name="shared.has(entry.id)"
          :picks="picks"
          :is-open="entry.id === opened"
          :website="website && fillable.has(entry.id) ? website : undefined"
          :filling="filling === entry.id"
          :outcome="outcome?.id === entry.id ? outcome : undefined"
          @copy="how => copy(entry.id, how)"
          @show="show(entry.id)"
          @hide="hide(entry.id)"
          @fill="fill(entry.id)"
          @open="open(entry.id)"
        />
      </div>
      <NoResults v-else-if="arranged.length" :kind="kind" class="mx-2 mt-2" @clear="clear" />
      <slot v-else name="empty" />
    </div>
  </div>
</template>
