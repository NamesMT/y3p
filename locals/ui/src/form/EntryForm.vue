<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { EntryView, FormChanges, FormValues, Problem, VaultView } from '../model'
import { t } from '@local/locales'
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, useTemplateRef, watch } from 'vue'
import { hueOf } from '../entry/colour'
import EntryTile from '../entry/EntryTile.vue'
import Generator from '../generator/Generator.vue'
import { speak } from '../lib/speak'
import { dateText } from '../lib/texts'
import LockedValue from '../locked/LockedValue.vue'
import { isSealed } from '../locked/texts'
import { Button, Field, Input, Notice, Select, Textarea } from '../parts'
import { isPasskeyOnly } from '../site-passkeys/entry'
import PasskeyPart from '../site-passkeys/PasskeyPart.vue'
import PasskeyTrash from '../site-passkeys/PasskeyTrash.vue'
import { focusAfterDialogs } from '../vault/focus'
import { useHiding } from '../vault/hiding'
import Pane from '../vault/Pane.vue'

import { algorithmNames, daysOf, isoDay, optionOf, secretName, secretOf } from '../vault/texts'
import IconPicker from './IconPicker.vue'
import { fits, tidyCodes } from './tidy-codes'
import UnsavedChanges from './UnsavedChanges.vue'
import { newValues } from './values'
import WebsiteList from './WebsiteList.vue'

/**
 * Adds or edits an entry. It keeps what is typed, and gives only what was changed.
 *
 * - `save` asks the app to save. While `saving` is true, the form takes nothing. When all is saved, the app
 *   takes the form away. If not, it says why: with `problem`, `errors`, `ChangedElsewhere` or `EntryGone`.
 * - `close` comes from Cancel and Escape, when nothing is left to save or the user discarded it. The app takes
 *   the form away, with its draft.
 * - Before every other way out, the app waits for `leave()`. That also holds for `trash`, `move` and
 *   `versions`, which only say what the user wants. `scan` leaves the form where it is: its answer goes to `take`.
 */
const {
  kind,
  entry = null,
  generate = false,
  values,
  changes: before = {},
  vaults,
  vault,
  errors: found = {},
  problem = null,
  saving = false,
} = defineProps<{
  kind: EntryType
  /** `null` for a new entry. */
  entry?: EntryView | null
  generate?: boolean
  companions?: readonly EntryView[]
  /** As they are saved, or `newValues()`. For an entry that exists, `secret`, `notes` and `recoveryCodes` are empty. */
  values: FormValues
  /** Changes to begin with: of a draft, or what was scanned. */
  changes?: FormChanges
  vaults: VaultView[]
  /** The number of the vault it is in, or will be. */
  vault: number
  /** What the app found wrong when it tried to save. Each goes away when its field changes. */
  errors?: Partial<Record<keyof FormValues, string>>
  problem?: Problem | null
  saving?: boolean
  /** The entry is in the trash, or erased: then it can only be saved. */
  gone?: boolean
  /** The form has the whole popup for itself. */
  inPopup?: boolean
  websiteAddress: (text: string) => string | null
  canCoverSubdomains: (address: string) => boolean | Promise<boolean>
}>()

const emit = defineEmits<{
  /**
   * After every change, for the draft, also with an address that is not added yet. Nothing in it: all is as it
   * was, except perhaps an address or a period that is wrong so far.
   */
  'change': [changes: FormChanges]
  'save': [changes: FormChanges]
  'close': []
  'update:vault': [number: number]
  /**
   * The saved secret, notes or recovery codes. The app gives them to `done`, and an empty text if there are none. With the extra lock,
   * it asks the user first, and keeps the key until the form is closed: from then on, the form takes a new secret. Only
   * then does the app know the settings of a code.
   */
  'show': [what: 'secret' | More, done: (text: string, settings?: CodeSettings) => void]
  /**
   * A new password. The app calls `done` when it is on the clipboard, and not before it is in the draft. If the
   * form is gone by then, the app makes `secretCopied` true in the draft, if the draft has that key.
   */
  'copy': [password: string, done: () => void]
  /** The secret, with the keyboard or the menu of Chrome. */
  'copied': []
  'scan': [from: 'picture' | 'link']
  'versions': []
  'move': []
  'trash': []
}>()

type More = 'notes' | 'recoveryCodes'
type CodeSettings = Pick<FormValues, 'algorithm' | 'digits' | 'period'>

const isNew = entry === null
const passkeyOnly = isPasskeyOnly(entry)

/** What is saved. The notes and recovery codes are `null` as long as nobody has seen them. */
const saved = reactive<Omit<FormValues, More> & Record<More, string | null>>({
  ...values,
  notes: isNew ? values.notes : null,
  recoveryCodes: isNew ? values.recoveryCodes : null,
})
const { copied: copiedBefore = [], secretCopied: wasCopied, ...typedBefore } = before
const form = reactive({
  ...values,
  ...typedBefore,
})
/** As typed */
const period = ref(String(form.period))
const website = ref('')
function isOpen(key: More) {
  return isNew
    ? form[key] !== ''
    : before[key] !== undefined
}
/** Which of these have a field now */
const opened = reactive<Record<More, boolean>>({
  notes: isOpen('notes'),
  recoveryCodes: isOpen('recoveryCodes'),
})

// A new entry has the colour of its name until the user picks one.
const hasOwnHue = ref(!isNew || before.hue !== undefined)
const hue = computed({
  get: () => hasOwnHue.value || !form.name.trim()
    ? form.hue
    : hueOf(form.name),
  set: (value) => {
    hasOwnHue.value = true
    form.hue = value
  },
})

function isPeriod(text: string): boolean {
  return /^\d{1,3}$/.test(text.trim()) && Number(text) >= 1 && Number(text) <= 300
}

/** Without spaces around it, but what is saved with some is no change. */
function tidy(now: string, was: string): string {
  return now === was
    ? was
    : now.trim()
}

/** Plain copies: the worker of the vault can't get Vue's proxies. */
const plainWebsites = () => form.websites.map(website => ({ ...website }))

const changes = computed<FormChanges>(() => {
  const now: FormValues = {
    ...form,
    websites: plainWebsites(),
    name: tidy(form.name, saved.name),
    account: tidy(form.account, saved.account),
    period: isPeriod(period.value)
      ? Number(period.value)
      : saved.period,
  }
  const keys = (Object.keys(now) as (keyof FormValues)[]).filter((key) => {
    // An empty field is one that nobody has filled. The saved secret stays.
    if (key === 'secret')
      return now.secret !== '' && now.secret !== saved.secret
    if (key === 'notes' || key === 'recoveryCodes')
      return opened[key] && now[key] !== saved[key]
    return JSON.stringify(now[key]) !== JSON.stringify(saved[key])
  })
  return Object.fromEntries(keys.map(key => [key, now[key]]))
})

// Generated passwords that were copied: a website may have any of them.

/** The last one that was generated */
const generated = ref(wasCopied === undefined
  ? undefined
  : before.secret)
/** In the order in which they were copied, also the one in the field */
const copies = ref(wasCopied
  ? [...copiedBefore, before.secret!]
  : copiedBefore)
const isGenerated = computed(() => form.secret === generated.value || copies.value.includes(form.secret))
function addCopy(password: string) {
  copies.value = [
    ...copies.value.filter(copy => copy !== password),
    password,
  ]
}
const copied = computed<FormChanges>(() => {
  const others = copies.value.filter(copy => copy !== form.secret).slice(-9)
  return {
    ...(others.length && { copied: others }),
    ...('secret' in changes.value && isGenerated.value && {
      secretCopied: copies.value.includes(form.secret),
    }),
  }
})
const hasKept = computed(() => copies.value.length > 0 && copies.value.at(-1) !== form.secret)
watch(hasKept, (now) => {
  if (now)
    speak(t('form.copiedBefore'))
})

/** For a new entry with its colour, also one that the user did not pick, and grey if the user did */
const all = computed<FormChanges>(() => ({
  ...changes.value,
  ...copied.value,
  ...(isNew && (hasOwnHue.value || hue.value !== null) && { hue: hue.value }),
}))
const isChanged = computed(() => Object.keys(all.value).length > 0
  || website.value.trim() !== ''
  || !isPeriod(period.value))

const websites = useTemplateRef('websites')
const forDraft = computed<FormChanges>(() => websites.value?.pending
  ? {
      ...all.value,
      websites: [
        ...plainWebsites(),
        websites.value.pending,
      ],
    }
  : all.value)
// `post`: before that, an address that was just added is still pending too.
watch(forDraft, (now, old) => {
  if (JSON.stringify(now) !== JSON.stringify(old))
    emit('change', now)
}, { flush: 'post' })

// The secret, the notes and the recovery codes

const shown = ref(false)
/** Nobody has shown anything of this form yet that has the extra lock. A draft with any of it needed the key to open. */
const isLocked = ref(!!entry && (entry.locked || isSealed(entry)) && ([
  'secret',
  'notes',
  'recoveryCodes',
  'algorithm',
  'digits',
  'period',
] as const).every(key => before[key] === undefined))
function unlock(settings?: CodeSettings) {
  if (!isLocked.value)
    return
  isLocked.value = false
  if (settings) {
    Object.assign(saved, settings)
    Object.assign(form, settings)
    period.value = String(settings.period)
  }
}
const isSecretNew = computed(() => 'secret' in changes.value)
function show() {
  if (isNew || form.secret !== '') {
    shown.value = true
    return
  }
  emit('show', 'secret', (text, settings) => {
    // Somebody may have typed in the meantime.
    if (form.secret === '')
      form.secret = saved.secret = text
    // The button that had the focus is gone.
    if (isLocked.value)
      focusAfterDialogs(() => document.getElementById('entry-secret'))
    unlock(settings)
    shown.value = !passkeyOnly
  })
}
function hide() {
  shown.value = false
  if (!isNew && !isSecretNew.value)
    form.secret = saved.secret = ''
}
useHiding(() => shown.value, hide)

function openField(key: More) {
  const focus = () => focusAfterDialogs(() => document.getElementById(`entry-${key}`))
  if (isNew) {
    opened[key] = true
    return focus()
  }
  emit('show', key, (text, settings) => {
    form[key] = saved[key] = text
    opened[key] = true
    unlock(settings)
    focus()
  })
}
for (const key of ['notes', 'recoveryCodes'] as const) {
  useHiding(() => !isNew && opened[key] && !(key in changes.value), () => {
    opened[key] = false
    form[key] = ''
    saved[key] = null
  })
}

/** What the button under the recovery codes makes of them. `null` if they look like one code per line. */
const tidied = computed(() => tidyCodes(form.recoveryCodes))
const untidied = ref<{ before: string, after: string } | null>(null)
const canUndo = computed(() => untidied.value?.after === form.recoveryCodes)
function tidyList() {
  untidied.value = { before: form.recoveryCodes, after: tidied.value! }
  form.recoveryCodes = tidied.value!
}
function undoTidy() {
  form.recoveryCodes = untidied.value!.before
  untidied.value = null
}

const generating = ref(generate && isNew && kind === 'password')
function use(password: string) {
  generated.value = form.secret = password
  shown.value = true
}
function copy() {
  // Another one may be in the field when this one is copied.
  const password = form.secret
  const counts = isGenerated.value
  emit('copy', password, () => {
    if (counts)
      addCopy(password)
  })
}
function copiedByHand(password: string) {
  addCopy(password)
  emit('copied')
}
/** Chrome copies or cuts it, without the button. The event also comes if nothing is marked. */
function onCopy(event: Event) {
  const { selectionStart, selectionEnd } = event.target as HTMLInputElement
  if (selectionStart === selectionEnd)
    return
  if (isGenerated.value)
    addCopy(form.secret)
  emit('copied')
}

const picking = ref(false)
const picker = useTemplateRef('picker')
async function openPicker() {
  picking.value = true
  await nextTick()
  picker.value!.focus()
}

// Mistakes

const errors = ref<Partial<Record<keyof FormValues, string>>>({})
const advanced = ref(false)

const fields: (keyof FormValues)[] = [
  'name',
  'account',
  'secret',
  'expiresOn',
  'websites',
  'algorithm',
  'digits',
  'period',
  'icon',
  'recoveryCodes',
  'notes',
]
const idOf = (key: keyof FormValues) => ({ websites: 'entry-website', expiresOn: 'entry-expiry' } as Record<string, string>)[key] ?? `entry-${key}`
for (const key of fields) {
  watch(() => key === 'period'
    ? period.value
    : form[key], () => {
    delete errors.value[key]
  })
}
function point(to: Partial<Record<keyof FormValues, string>>) {
  errors.value = { ...to }
  advanced.value ||= !!(to.algorithm || to.digits || to.period)
  const first = fields.find(key => to[key])
  if (first)
    focusAfterDialogs(() => document.getElementById(idOf(first)))
}
watch(() => found, point)
watch(() => problem, (now) => {
  if (now)
    speak(t('form.notSavedSpoken', { problem: now.text }))
})

const nameOfSecret = computed(() => secretName(secretOf[kind]))

/** Whether the app has something to save now. */
function submit(): boolean {
  if (saving)
    return true
  const wrong: typeof errors.value = {}
  // One that came without a name can stay so.
  if (!form.name.trim() && (isNew || saved.name))
    wrong.name = t('form.giveName')
  if (isNew && !form.secret.trim())
    wrong.secret = t('form.enterSecret', { kind })
  if (kind === 'code' && !isPeriod(period.value))
    wrong.period = t('form.wrongPeriod')
  if (opened.recoveryCodes && !fits(form.recoveryCodes))
    wrong.recoveryCodes = t('form.tooManyCodes')
  const isTaken = websites.value?.take() ?? true
  if (!isTaken && !Object.keys(wrong).length)
    focusAfterDialogs(() => document.getElementById('entry-website'))
  point(wrong)
  if (!isTaken || Object.keys(wrong).length)
    return false

  if (isChanged.value || isNew)
    emit('save', all.value)
  else
    emit('close')
  return true
}

// Leaving

const asks = ref(false)
let answer: ((isGone: boolean) => void) | undefined
function finish(isGone: boolean) {
  answer?.(isGone)
  answer = undefined
}

/**
 * Asks about unsaved changes, if there are any. `true` as soon as the form may go, or is gone after a save
 * began. `false` if the user goes on with it, if it could not be saved, or if the form went away without an
 * answer.
 *
 * The form cannot tell why it was taken away during a save: all is saved, or the vault has locked. So after
 * `true`, the app checks that the vault is still open before it goes on.
 */
function leave(): Promise<boolean> {
  if (!isChanged.value && !saving)
    return Promise.resolve(true)
  finish(false)
  asks.value = !saving
  return new Promise((resolve) => {
    answer = resolve
  })
}

/** Fills in what a QR code or a setup link says. A name and an account that somebody typed stay. */
function take({ name = '', account = '', websites: found = [], ...read }: FormChanges) {
  if (saving)
    return
  const { secret, algorithm, digits, period: seconds } = {
    ...newValues(),
    ...read,
  }
  Object.assign(form, { secret, algorithm, digits })
  period.value = String(seconds)
  if (!form.name.trim())
    form.name = name
  if (!form.account.trim())
    form.account = account
  form.websites = [
    ...form.websites,
    ...found.filter(({ address }) => !form.websites.some(website => website.address === address)),
  ]
  // Unusual settings are not taken without showing them.
  advanced.value ||= algorithm !== 'sha1' || digits !== 6 || seconds !== 30
}
defineExpose({ leave, take })

function onAnswer(given: 'keep' | 'save' | 'discard') {
  if (given === 'discard')
    finish(true)
  else if (given === 'keep' || !submit())
    finish(false)
}
watch(() => saving, (isSaving) => {
  if (!isSaving)
    finish(false)
})
// If the vault locks while the question is open, nobody has answered it.
onBeforeUnmount(() => finish(!asks.value))

async function cancel() {
  if (await leave())
    emit('close')
}

// Keys

function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape' && !event.repeat && !event.defaultPrevented) {
    // Otherwise the same key closes the question again, or the popup.
    event.stopPropagation()
    event.preventDefault()
    cancel()
  }
  else if (event.key === 'Enter' && event.target instanceof HTMLInputElement && !event.isComposing) {
    submit()
  }
}
/** What is changed while it is being saved would be lost. Lists and sliders begin at `pointerdown`. */
function stopWhileSaving(event: Event) {
  if (saving && !(event instanceof KeyboardEvent && event.key === 'Tab')) {
    event.preventDefault()
    event.stopImmediatePropagation()
  }
}

onMounted(() => document.getElementById('entry-name')?.focus())

// Texts and choices

/** A token is for programs, which have no second step. */
const canHaveCodes = kind !== 'token' || !!entry?.hasRecoveryCodes

const title = computed(() => {
  if (!isNew) {
    return saved.name
      ? t('form.editTitle', { name: saved.name })
      : t('form.editTitleUnnamed')
  }
  const to = vaults.find(({ number }) => number === vault)?.name
  return to
    ? t('form.addTitleTo', { kind, vault: to })
    : t('form.addTitle', { kind })
})
const choices = computed(() => vaults.filter(({ removed }) => !removed).map(optionOf))
const algorithms = Object.entries(algorithmNames).map(([value, label]) => ({ value: value as FormValues['algorithm'], label }))
const digits = [6, 7, 8].map(number => ({
  value: String(number),
  label: String(number),
}))
</script>

<!-- Not a `<form>`: Chrome's own checks and Reka's hidden fields for it are not wanted. -->
<template>
  <Pane
    :title="title"
    :in-popup="inPopup"
    :pinned="!inPopup"
    tabindex="-1"
    class="outline-none"
    @keydown="onKey"
    @keydown.capture="stopWhileSaving"
    @pointerdown.capture="stopWhileSaving"
    @click.capture="stopWhileSaving"
    @beforeinput.capture="stopWhileSaving"
  >
    <template #actions>
      <Button kind="quiet" data-back @click="cancel">
        {{ t('common.cancel') }}
      </Button>
      <Button :loading="saving" @click="submit">
        {{ t('common.save') }}
      </Button>
    </template>

    <Notice v-if="problem" warning :title="t('common.notSaved')">
      {{ problem.text }}
      <template #actions>
        <Button :loading="saving" @click="submit">
          {{ problem.action ?? t('common.tryAgain') }}
        </Button>
      </template>
    </Notice>

    <div class="grid gap-x-2.5 gap-y-4 sm:grid-cols-2 look-compact:gap-y-3">
      <Field v-if="isNew && choices.length > 1" id="entry-vault" :label="t('vault.label')">
        <Select :model-value="String(vault)" :options="choices" @update:model-value="number => $emit('update:vault', Number(number))" />
      </Field>
      <Field id="entry-name" :label="t('field.name')" :required="isNew || !!saved.name" :error="errors.name">
        <Input v-model="form.name" />
      </Field>
      <Field id="entry-account" :label="kind === 'token' ? t('field.usedFor') : t('field.account')" :error="errors.account" :class="isNew && choices.length > 1 && 'sm:col-span-2'">
        <Input v-model="form.account" />
      </Field>
    </div>

    <PasskeyPart v-if="entry?.sitePasskey" :passkey="entry.sitePasskey" />
    <div>
      <Field id="entry-secret" :required="isNew" :label="kind === 'password' && !isNew && isSecretNew ? t('form.newPassword') : passkeyOnly ? t('sitePasskeys.optionalPassword') : nameOfSecret" :hint="isNew || passkeyOnly ? undefined : isLocked ? t('locked.formHint') : t('form.changeSecret', { kind })" :error="errors.secret">
        <Button v-if="isLocked && passkeyOnly" id="entry-secret" kind="quiet" @click="show">
          {{ t('common.unlock') }}
        </Button>
        <div v-else-if="isLocked" class="flex flex-wrap items-center gap-4">
          <LockedValue />
          <Button id="entry-secret" kind="quiet" :aria-label="t('form.showSecret', { kind })" @click="show">
            {{ t('common.show') }}
          </Button>
        </div>
        <div v-else class="flex flex-wrap gap-2.5">
          <Input v-model="form.secret" :type="shown ? 'text' : 'password'" :placeholder="isNew || passkeyOnly ? '' : '••••••••••••••••'" class="flex-1 basis-45" @copy="onCopy" @cut="onCopy" />
          <Button v-if="!passkeyOnly || form.secret" kind="quiet" :aria-label="t(shown ? 'form.hideSecret' : 'form.showSecret', { kind })" @click="shown ? hide() : show()">
            {{ shown ? t('common.hide') : t('common.show') }}
          </Button>
          <template v-if="kind === 'password'">
            <Button v-if="isSecretNew" kind="quiet" :aria-label="t('form.copyPassword')" @click="copy">
              {{ t('common.copy') }}
            </Button>
            <Button kind="quiet" @click="generating = true">
              {{ t('form.generate') }}
            </Button>
          </template>
        </div>
      </Field>
      <p v-if="hasKept" class="mt-1.25 text-small text-muted-foreground">
        {{ t('form.copiedBefore') }}
      </p>
      <div v-if="isNew && kind === 'code'" class="mt-2.5 flex flex-wrap justify-between gap-x-4">
        <Button kind="link" @click="$emit('scan', 'picture')">
          {{ t('form.readPicture') }}
        </Button>
        <Button kind="link" @click="$emit('scan', 'link')">
          {{ t('form.pasteLink') }}
        </Button>
      </div>
    </div>
    <Generator v-if="kind === 'password'" v-model:open="generating" @use="use" @copied="copiedByHand" />

    <Field v-if="kind === 'token'" id="entry-expiry" :label="t('form.expiresOn')" :hint="t('form.expiresHint')" :error="errors.expiresOn">
      <Input type="date" min="1970-01-01" max="9999-12-31" :model-value="form.expiresOn === null ? '' : isoDay(form.expiresOn)" @update:model-value="date => form.expiresOn = daysOf(date ?? '')" />
    </Field>
    <WebsiteList v-else ref="websites" v-model="form.websites" v-model:typed="website" :website-address="websiteAddress" :can-cover-subdomains="canCoverSubdomains" :error="errors.websites" />

    <details v-if="kind === 'code' && !isLocked" class="border-t pt-4 look-compact:pt-3" :open="advanced" @toggle="advanced = ($event.target as HTMLDetailsElement).open">
      <summary class="cursor-pointer">
        <b class="font-650">{{ t('form.advanced') }}</b>
        <span class="block text-small text-muted-foreground">{{ t('form.advancedAbout') }}</span>
      </summary>
      <div class="grid mt-3 gap-x-2.5 gap-y-4 sm:grid-cols-3">
        <Field id="entry-algorithm" :label="t('field.algorithm')" :error="errors.algorithm">
          <Select v-model="form.algorithm" :options="algorithms" />
        </Field>
        <Field id="entry-digits" :label="t('field.digitsOfCode')" :error="errors.digits">
          <Select :model-value="String(form.digits)" :options="digits" @update:model-value="number => form.digits = Number(number)" />
        </Field>
        <Field id="entry-period" :label="t('field.period')" :error="errors.period">
          <Input v-model="period" inputmode="numeric" />
        </Field>
      </div>
    </details>

    <IconPicker v-if="picking" ref="picker" v-model:icon="form.icon" v-model:hue="hue" :name="form.name" />
    <div v-if="!picking || !opened.notes || (canHaveCodes && !opened.recoveryCodes)" class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
      <EntryTile v-if="!picking" :entry="{ name: form.name, icon: form.icon, hue }" />
      <Button v-if="!picking" id="entry-icon" kind="link" @click="openPicker">
        {{ t('form.changeIcon') }}
      </Button>
      <Button v-if="canHaveCodes && !opened.recoveryCodes" kind="link" @click="openField('recoveryCodes')">
        {{ entry?.hasRecoveryCodes ? t('entry.showRecoveryCodes') : t('form.addRecoveryCodes') }}
      </Button>
      <Button v-if="!opened.notes" kind="link" @click="openField('notes')">
        {{ isNew ? t('form.addNotes') : t('entry.showNotes') }}
      </Button>
    </div>
    <div v-if="opened.recoveryCodes">
      <Field id="entry-recoveryCodes" :label="t('field.siteRecoveryCodes')" :hint="t('form.recoveryCodesHint')" :error="errors.recoveryCodes">
        <Textarea v-model="form.recoveryCodes" />
      </Field>
      <Button v-if="canUndo" kind="link" @click="undoTidy">
        {{ t('form.undoTidy') }}
      </Button>
      <Button v-else-if="tidied !== null" kind="link" @click="tidyList">
        {{ t('form.tidyCodes') }}
      </Button>
    </div>
    <Field v-if="opened.notes" id="entry-notes" :label="t('field.notes')" :error="errors.notes">
      <Textarea v-model="form.notes" />
    </Field>

    <template v-if="entry">
      <div class="flex flex-wrap items-center gap-3 border-b pb-3">
        <div class="min-w-0 flex-1 basis-40">
          <b class="font-650">{{ t('entry.earlierVersions') }}</b>
          <p v-if="entry.changed" class="text-small text-muted-foreground wrap-anywhere">
            {{ t('form.lastChanged', { date: dateText(entry.changed.at), device: entry.changed.device }) }}
          </p>
        </div>
        <Button v-if="!gone" kind="quiet" :aria-label="t('form.viewVersions')" @click="$emit('versions')">
          {{ t('form.view') }}
        </Button>
      </div>
      <PasskeyTrash v-if="!gone" :entry="entry" :companions="companions" />
      <div v-if="!gone" class="flex flex-wrap gap-2.5">
        <Button kind="danger" @click="$emit('trash')">
          {{ t('entry.toTrash') }}
        </Button>
        <Button v-if="choices.length > 1" kind="quiet" @click="$emit('move')">
          {{ t('entry.toVault') }}
        </Button>
      </div>
    </template>
    <UnsavedChanges v-model:open="asks" :copied="!!(all.copied || all.secretCopied)" @answer="onAnswer" />
  </Pane>
</template>
