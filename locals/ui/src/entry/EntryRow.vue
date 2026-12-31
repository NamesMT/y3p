<script setup lang="ts">
import type { Ref } from 'vue'
import type { CopyHow, EntryView, Outcome, Shown } from '../model'
import { t } from '@local/locales'
import { ChevronRight, Eye, EyeOff } from '@lucide/vue'
import { computed } from 'vue'
import { secondsLeft, useNow } from '../lib/clock'
import LockMark from '../locked/LockMark.vue'
import { isSealed } from '../locked/texts'
import { Button, IconButton } from '../parts'
import { isPasskeyOnly } from '../site-passkeys/entry'
import EntryCode from './EntryCode.vue'
import EntryTile from './EntryTile.vue'
import FillLine from './FillLine.vue'
import { entryName, expiry, outcomeText, spokenName } from './texts'

/** A row of the grid in `EntryList`: one cell copies or opens, one shows, one opens on a narrow page, and one fills. */
const { entry, shown, outcome, picks } = defineProps<{
  /** Of the cell that copies or opens. The search field points to it. */
  cell: string
  entry: EntryView
  /** Always the same one, so that a new code draws only the code again and not the row */
  shown: Readonly<Ref<Shown | undefined>>
  /** Enter takes this one, and only its buttons can be reached with Tab. */
  current: boolean
  /** Of the page that is open, if this entry can be filled there */
  website?: string
  filling?: boolean
  outcome?: Outcome
  /** A click asks for filling and not for copying. Whoever gets `copy` does that. */
  picks?: boolean
  /** A click opens the entry, and copies nothing. */
  opens?: boolean
  /** A click copies, and a button at the end opens the entry. */
  hasPage?: boolean
  /** Another entry has the same name: the account gets lines of its own, as wide as the row. */
  sharesName?: boolean
  /** It is shown beside the list. */
  isOpen?: boolean
}>()
defineEmits<{ copy: [how?: CopyHow], show: [], hide: [], fill: [], open: [] }>()

const now = useNow()
const passkeyOnly = computed(() => isPasskeyOnly(entry))

/** In milliseconds: how long the next code may take before the row counts as hidden. The eye would flicker. */
const RENEWAL = 3000

const text = computed(() => shown.value && 'text' in shown.value
  ? shown.value.text
  : null)
const isShown = computed(() => text.value !== null || (!!shown.value && 'code' in shown.value && shown.value.until + RENEWAL > now.value))

const expires = computed(() => entry.expiresOn === null
  ? null
  : expiry(entry.expiresOn, now.value))
/** Not spoken: it would give the button another name every second. */
const left = computed(() => entry.kind === 'code' && entry.period !== null && entry.period !== 30
  ? t('entry.secondsLeft', {
      seconds: secondsLeft(entry.period, now.value),
    })
  : null)
const copyName = computed(() => [
  spokenName(picks && entry.kind !== 'token'
    ? 'fill'
    : 'copy', entry),
  entry.sitePasskey && t('sitePasskeys.inEntry'),
  entry.locked && t('locked.name'),
  expires.value,
].filter(Boolean).join('. '))
</script>

<!--
  A click anywhere but on the other buttons copies or opens. The name of the button hides what is in it from a screen
  reader: a code is never spoken.
-->
<template>
  <div role="row" class="group mb-rowgap" :data-current="current || undefined">
    <div
      class="flex flex-wrap cursor-pointer items-center rounded-ctl px-1.5 hover:bg-card group-data-[current]:(bg-card outline-1 outline-input outline -outline-offset-1) look-large:bg-card look-compact:group-odd:bg-card look-compact:hover:shadow-[inset_0_0_0_1px_var(--border)] look-large:hover:shadow-[inset_0_0_0_1px_var(--border)]"
      @click="opens || passkeyOnly ? $emit('open') : $emit('copy', $event.ctrlKey || $event.metaKey ? 'withCtrl' : undefined)"
    >
      <div :id="cell" role="gridcell" :aria-selected="opens ? isOpen : undefined" class="min-w-0 flex-1">
        <button
          type="button"
          tabindex="-1"
          :aria-label="opens || passkeyOnly ? undefined : copyName"
          class="min-h-row w-full flex cursor-pointer items-center gap-2.5 px-0.5 py-1.5 look-compact:py-0.75 look-large:(gap-3 px-1.5 py-2) text-left"
          :class="entry.kind !== 'code' && 'look-large:min-h-[calc(var(--row)*0.8)]'"
        >
          <EntryTile :entry="entry" />
          <span class="min-w-0 flex flex-1 flex-wrap items-center gap-x-2.5 look-large:(flex-col items-start)">
            <span :class="sharesName ? 'contents' : hasPage ? 'min-w-0 flex-[1_1_7rem] wrap-anywhere look-large:(max-w-full flex-none)' : 'min-w-0 flex-[1_1_9rem] wrap-anywhere look-large:(max-w-full flex-none)'">
              <b class="font-semibold" :class="sharesName ? 'min-w-0 flex-[1_1_9rem] wrap-anywhere look-large:(max-w-full flex-none)' : 'mr-1.5 look-calm:mr-0'"><bdi>{{ entryName(entry) }}</bdi><LockMark v-if="entry.locked" :aria-hidden="(!opens && !passkeyOnly) || undefined" class="ml-1" /></b>
              {{ ' ' }}<span v-if="entry.account || expires || left" class="text-small text-muted-foreground" :class="sharesName ? 'order-last basis-full min-w-0 wrap-anywhere look-large:(order-none max-w-full basis-auto)' : 'look-calm:block'">
                <bdi v-if="entry.account">{{ entry.account }}</bdi>{{ entry.account && expires && ' · ' }}{{ expires }}<span v-if="left" aria-hidden="true">{{ (entry.account || expires) && ' · ' }}{{ left }}</span>
              </span>
            </span>
            <span v-if="entry.sitePasskey" class="text-small wrap-anywhere">{{ t('sitePasskeys.inEntry') }}</span>
            <span v-if="!passkeyOnly && isSealed(entry) && !isShown" class="text-small text-muted-foreground" aria-hidden="true">{{ t('locked.value') }}</span>
            <EntryCode v-else-if="entry.kind === 'code'" :shown="shown" />
            <span v-else-if="!passkeyOnly && text === null" class="whitespace-nowrap" aria-hidden="true">••••••••</span>
          </span>
        </button>
      </div>
      <div v-if="!opens && !passkeyOnly" role="gridcell">
        <IconButton
          :label="spokenName(isShown ? 'hide' : 'show', entry)"
          :tabindex="current ? 0 : -1"
          class="text-muted-foreground hover:text-foreground look-compact:[&_svg]:size-4"
          @click.stop="isShown ? $emit('hide') : $emit('show')"
        >
          <EyeOff v-if="isShown" />
          <Eye v-else />
        </IconButton>
      </div>
      <div v-if="hasPage" role="gridcell">
        <IconButton
          :label="spokenName('open', entry)"
          :tabindex="current ? 0 : -1"
          data-open
          @click.stop="$emit('open')"
        >
          <ChevronRight />
        </IconButton>
      </div>
      <!-- The whole password or token, however long it is -->
      <div v-if="text !== null" role="gridcell" class="basis-full px-0.5 pb-2">
        <p class="max-h-40 overflow-y-auto whitespace-pre-wrap wrap-anywhere" tabindex="-1" data-secret>
          {{ text }}
        </p>
      </div>
      <div v-if="website && !passkeyOnly" role="gridcell" class="basis-full pb-2">
        <FillLine :website="website" :entry="entry" :filling="filling" :tabindex="current ? 0 : -1" @click.stop="$emit('fill')" />
      </div>
    </div>
    <div v-if="outcome" role="gridcell" class="mx-2 my-1">
      <div v-if="outcome.type === 'copyFailed'" class="flex flex-wrap items-center justify-between gap-2.5 py-1">
        <span class="text-small text-warning font-650">{{ outcomeText(outcome, entry.kind ?? 'code', now) }}</span>
        <Button kind="quiet" @click="$emit('copy', 'again')">
          {{ t('common.tryAgain') }}
        </Button>
      </div>
      <p v-else class="rounded-ctl bg-foreground px-3 py-2 text-small text-background wrap-anywhere">
        {{ outcomeText(outcome, entry.kind ?? 'code', now) }}
      </p>
    </div>
  </div>
</template>
