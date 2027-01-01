<script setup lang="ts">
import type { HistoryField } from '@y3p/core'
import type { EntryView, RecoveryCodeView, Shown } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import EntryTile from '../entry/EntryTile.vue'
import { codeText, entryName } from '../entry/texts'
import Problem from '../lib/Problem.vue'
import { dateText } from '../lib/texts'
import LockedValue from '../locked/LockedValue.vue'
import LockMark from '../locked/LockMark.vue'
import { isSealed, unreadableText } from '../locked/texts'
import { Button, Notice } from '../parts'
import { isPasskeyOnly } from '../site-passkeys/entry'
import PasskeyPart from '../site-passkeys/PasskeyPart.vue'
import PasskeyTrash from '../site-passkeys/PasskeyTrash.vue'
import { useHiding } from './hiding'
import RecoveryCodes from './RecoveryCodes.vue'
import { expiryText, websiteWithMatch } from './texts'

/**
 * One entry, beside the list. The app fetches a secret when `show` asks for it, and drops it at `hide`, which
 * also comes after 30 seconds and before the entry goes from the screen. Give it the id of the entry as `key`.
 * Those in `entry.sealed` have the extra lock: the app asks the user before each `show` and `copy` of them.
 */
const { entry, shown = null, notes = null, code = null, recoveryCodes = null, unreadable = [] } = defineProps<{
  entry: EntryView
  companions?: readonly EntryView[]
  /** The code, password or token. For a code, the app gives the next one when it is due. */
  shown?: Shown | null
  /** `null` while they are hidden, and empty if there are none. */
  notes?: string | null
  /** The one-time code beside a password */
  code?: Shown | null
  /** Of a website. `null` while they are hidden */
  recoveryCodes?: readonly RecoveryCodeView[] | null
  /** The secrets that did not open the last time, although the key was right */
  unreadable?: HistoryField[]
  /** Of a vault that cannot be changed. */
  readOnly?: boolean
  /** There is another vault. */
  movable?: boolean
}>()
const emit = defineEmits<{
  copy: [what?: 'code']
  show: [what: 'secret' | 'notes' | 'code' | 'recoveryCodes']
  hide: [what: 'secret' | 'notes' | 'code' | 'recoveryCodes']
  /** One that is on the screen */
  copyRecoveryCode: [text: string]
  markRecoveryCode: [id: string, used: boolean]
  open: [entry: EntryView]
  edit: []
  versions: []
  move: []
  /** For `LockEntry` */
  lock: []
  /** Of an entry that is locked already: what another device brought, or what this one still has. Only `AskForEntry` comes before it. */
  lockRest: []
  /** For `RemoveLock` */
  removeLock: []
  trash: []
}>()

useHiding(() => !!shown, () => emit('hide', 'secret'))
useHiding(() => notes !== null, () => emit('hide', 'notes'))
useHiding(() => !!code, () => emit('hide', 'code'))
useHiding(() => !!recoveryCodes, () => emit('hide', 'recoveryCodes'))

const passkeyOnly = computed(() => isPasskeyOnly(entry))
const about = computed(() => [
  entry.account !== entry.sitePasskey?.userName && entry.account,
  entry.expiresOn !== null && expiryText(entry.expiresOn),
].filter(Boolean).join(' · '))
/** Of something that can't make codes, such as an entry in the trash */
const setupKey = computed(() => entry.kind === 'code' && !!shown && 'text' in shown)
const secret = computed(() => {
  if (!shown) {
    return entry.kind === 'code'
      ? '••• •••'
      : '••••••••'
  }
  return 'code' in shown
    ? codeText(shown.code)
    : shown.text
})
</script>

<template>
  <article class="grid grid-cols-[minmax(0,1fr)] content-start gap-4 px-5 pb-7 pt-4.5 md:overflow-y-auto look-compact:(gap-3 px-3.5 pt-3)">
    <div>
      <div class="flex items-center gap-2.5">
        <EntryTile :entry="entry" />
        <h2 tabindex="-1" class="min-w-0 max-md:(shadow-none! outline-none!) text-title font-650 leading-tight wrap-anywhere">
          <bdi>{{ entryName(entry) }}</bdi><LockMark v-if="entry.locked" class="ml-2" />
        </h2>
      </div>
      <p v-if="about" class="mt-2.5 text-muted-foreground wrap-anywhere">
        {{ about }}
      </p>
    </div>

    <Notice v-if="entry.kind === null || !entry.canEdit" :title="t('entry.newer')">
      {{ entry.kind === null ? t('entry.newerSee') : t('entry.newerEdit') }}
    </Notice>
    <Notice v-if="entry.conflicts.length" warning :title="t('versions.conflict')">
      {{ t('entry.conflictAbout') }}
      <template #actions>
        <Button @click="$emit('versions')">
          {{ t('entry.compare') }}
        </Button>
      </template>
    </Notice>

    <Notice v-if="entry.partlyLocked || entry.unsealedHere" warning :title="t('locked.partly')">
      {{ t(entry.partlyLocked ? 'locked.partlyAbout' : 'locked.unsealedHere') }}
      <template v-if="entry.canEdit && !readOnly" #actions>
        <Button @click="$emit('lockRest')">
          {{ t('locked.lockRest') }}
        </Button>
      </template>
    </Notice>
    <Problem v-for="field in unreadable" :key="field" v-bind="unreadableText(field, entry.name)" />

    <PasskeyPart :passkey="entry.sitePasskey" :companions="companions" @open="$emit('open', $event)" />
    <template v-if="entry.kind && !passkeyOnly">
      <p v-if="isSealed(entry) && !shown" class="text-[calc(var(--text)+0.3125rem)] font-650">
        <LockedValue />
      </p>
      <p
        v-else
        :aria-hidden="!shown || undefined"
        data-secret
        class="leading-[1.1] wrap-anywhere"
        :class="entry.kind === 'code' ? 'text-[2.25rem] look-large:text-[2.875rem] [font-weight:var(--code-weight)] tracking-[var(--code-tracking)]' : 'text-[calc(var(--text)+0.3125rem)] font-650 whitespace-pre-wrap'"
      >
        {{ secret }}
      </p>
      <p v-if="setupKey" class="text-small text-muted-foreground">
        {{ t('field.otp') }}
      </p>
    </template>
    <PasskeyTrash v-if="!entry.canEdit && !readOnly" :entry="entry" :companions="companions" />
    <div v-if="entry.kind && (!passkeyOnly || !readOnly)" class="flex flex-wrap gap-2.5">
      <template v-if="!passkeyOnly">
        <Button @click="$emit('copy')">
          {{ t('common.copy') }}
        </Button>
        <Button kind="quiet" @click="shown ? $emit('hide', 'secret') : $emit('show', 'secret')">
          {{ shown ? t('common.hide') : t('common.show') }}
        </Button>
      </template>
      <Button v-if="entry.canEdit && !readOnly" :kind="passkeyOnly ? 'main' : 'quiet'" data-focus @click="$emit('edit')">
        {{ t('entry.edit') }}
      </Button>
      <Button v-else-if="!readOnly" kind="danger" @click="$emit('trash')">
        {{ t('entry.toTrash') }}
      </Button>
    </div>

    <dl class="grid grid-cols-[minmax(0,1fr)] gap-3 wrap-anywhere [&_dt]:(text-small text-muted-foreground)">
      <div v-if="entry.codeBeside">
        <dt>{{ t('field.oneTimeCode') }}</dt>
        <dd class="mt-0.5 flex flex-wrap items-center gap-2.5">
          <span v-if="code" data-secret class="font-650 wrap-anywhere">{{ 'code' in code ? codeText(code.code) : code.text }}</span>
          <Button kind="link" :aria-label="t('entry.copyOneTime')" @click="$emit('copy', 'code')">
            {{ t('common.copy') }}
          </Button>
          <Button kind="link" :aria-label="code ? t('entry.hideOneTime') : t('entry.showOneTime')" @click="code ? $emit('hide', 'code') : $emit('show', 'code')">
            {{ code ? t('common.hide') : t('common.show') }}
          </Button>
        </dd>
      </div>
      <div v-if="entry.websites.length && !passkeyOnly">
        <dt>{{ t('entry.fillsOn') }}</dt>
        <dd v-for="website in entry.websites" :key="website.address" class="mt-0.5">
          {{ websiteWithMatch(website) }}
        </dd>
      </div>
      <RecoveryCodes
        v-if="entry.kind && entry.hasRecoveryCodes"
        :codes="recoveryCodes"
        :sealed="entry.sealed.includes('siteRecoveryCodes')"
        :read-only="readOnly || !entry.canEdit"
        @show="$emit('show', 'recoveryCodes')"
        @hide="$emit('hide', 'recoveryCodes')"
        @copy="text => $emit('copyRecoveryCode', text)"
        @mark="(id, used) => $emit('markRecoveryCode', id, used)"
      />
      <div v-if="entry.kind">
        <dt>{{ t('field.notes') }}</dt>
        <dd class="mt-0.5 flex flex-wrap items-center gap-x-2.5">
          <p v-if="notes !== null" class="basis-full whitespace-pre-wrap">
            {{ notes || t('entry.noNotes') }}
          </p>
          <LockedValue v-else-if="entry.sealed.includes('notes')" />
          <Button v-if="notes !== ''" kind="link" :aria-label="notes === null ? t('entry.showNotes') : t('entry.hideNotes')" @click="notes === null ? $emit('show', 'notes') : $emit('hide', 'notes')">
            {{ notes === null ? t('common.show') : t('common.hide') }}
          </Button>
        </dd>
      </div>
      <div v-if="entry.changed">
        <dt>{{ t('entry.lastChanged') }}</dt>
        <dd class="mt-0.5">
          {{ entry.changed.device ? t('entry.changedOn', { date: dateText(entry.changed.at), device: entry.changed.device }) : dateText(entry.changed.at) }}
        </dd>
        <dd v-if="entry.kind">
          <Button kind="link" @click="$emit('versions')">
            {{ t('entry.earlierVersions') }}
          </Button>
        </dd>
      </div>
    </dl>
    <div v-if="entry.canEdit && !readOnly" class="flex flex-wrap gap-x-5">
      <Button v-if="movable" kind="link" @click="$emit('move')">
        {{ t('entry.toVault') }}
      </Button>
      <Button kind="link" @click="entry.locked ? $emit('removeLock') : $emit('lock')">
        {{ entry.locked ? t('locked.remove') : t('locked.add') }}
      </Button>
    </div>
  </article>
</template>
