<script setup lang="ts">
import type { EntryType, HistoryField } from '@y3p/core'
import type { DraftView, FormChanges, FormValues, FoundCode, LockAfter, Outcome, RecoveryCodeView, Shown } from '../src/index'
import type { Entry } from './page-data'
import { Plus } from '@lucide/vue'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { ChangedElsewhere, CodeFrom, DraftFound, EarlierVersions, EntryDetail, EntryForm, EntryGone, EntryList, IconButton, LockScreen, MoveEntry, newValues, PageParts, secretOf, toast, Trash, TrashDue, useNarrow, VaultFrame } from '../src/index'
import * as data from './page-data'

// The full page with invented data. It does what the app does with the events, but saves nothing.
// `?save=` says how the first try to save ends: `slow`, `full`, `key`, `changed`, `trash` or `erased`.
// `?drafts` begins with drafts, and `?locked` with an extra lock on GitHub.

const address = new URLSearchParams(location.search)
let nextSave = address.get('save')

const vaults = ref(data.vaults)
const entries = ref(data.entries())
/** Without any question: `locked.html` has these. */
function setLock({ view }: Entry, locked: boolean) {
  view.locked = locked
  view.sealed = locked
    ? [secretOf[view.kind!], 'notes']
    : []
}
if (address.has('locked'))
  entries.value.filter(({ view }) => view.name === 'GitHub').forEach(entry => setLock(entry, true))
const vault = ref(1)
const shows = ref<EntryType | 'trash' | 'settings'>('code')
const query = ref('')
const chosenId = ref<string>()
const editing = ref<{ entry: Entry | null, kind: EntryType, changes: FormChanges }>()
const versionsOpen = ref(false)
const drafts = ref<DraftView[]>(address.has('drafts')
  ? data.drafts
  : [])
/** How often Chrome copied the secret of the form */
const byHand = ref(0)
/** What the open form gave last, and what it had given when the vault locked */
const draft = ref<FormChanges>({})
let kept: FormChanges | undefined
const isDueHidden = ref(false)
/** Another one for each form that is opened */
const tries = ref(0)

const current = computed(() => vaults.value.find(({ number }) => number === vault.value)!)
const own = computed(() => entries.value.filter(entry => entry.vault === vault.value))
const live = computed(() => own.value.filter(({ view }) => view.inTrashSince === null))
const inTrash = computed(() => own.value.filter(({ view }) => view.inTrashSince !== null).map(({ view }) => view))
const due = computed(() => inTrash.value.filter(({ inTrashSince }) => Date.now() - inTrashSince! > 30 * 24 * 60 * 60 * 1000).map(({ id }) => id))
/** The first draft, as if it was of the entry that is due */
const trashDrafts = computed(() => drafts.value.slice(0, 1).map(draft => ({ ...draft, entry: due.value[0] ?? null })))
const list = computed(() => live.value.filter(({ view }) => view.kind === shows.value))
const isNarrow = useNarrow()
/** On a wide page, the first one is open from the start. */
const chosen = computed(() => list.value.find(({ view }) => view.id === chosenId.value) ?? (isNarrow.value ? undefined : list.value[0]))
const front = computed(() => {
  if (!current.value.open) {
    return shows.value === 'settings'
      ? 'page'
      : null
  }
  if (editing.value || versionsOpen.value)
    return 'own'
  return shows.value === 'trash' || shows.value === 'settings' || chosen.value
    ? 'page'
    : null
})
function toList() {
  if (shows.value === 'trash' || shows.value === 'settings')
    shows.value = 'code'
  chosenId.value = undefined
}
const outcome = ref<Outcome | null>(null)
const count = (kind: EntryType) => live.value.filter(({ view }) => view.kind === kind).length
const counts = computed(() => current.value.open
  ? {
      code: count('code'),
      password: count('password'),
      token: count('token'),
      trash: inTrash.value.length,
    }
  : null)

// Every way out of a form

const frame = useTemplateRef('frame')
const form = useTemplateRef('form')
async function go(then: () => void) {
  if (editing.value && form.value && !await form.value.leave())
    return
  editing.value = undefined
  versionsOpen.value = false
  then()
}
function toVault(number: number) {
  return go(() => {
    vault.value = number
  })
}
function show(what: typeof shows.value) {
  return go(() => {
    shows.value = what
    query.value = ''
  })
}
function lock() {
  return go(() => {
    current.value.open = false
  })
}
// As if the time was up: this never waits for a form.
addEventListener('lock-now', () => {
  if (editing.value && address.has('drafts')) {
    kept = JSON.parse(JSON.stringify(draft.value))
    drafts.value = data.drafts
  }
  editing.value = undefined
  current.value.open = false
})
const lockAfter = ref<LockAfter>(30)
/** With any password */
function unlock() {
  current.value.open = true
  current.value.name ??= 'Work'
}

// An entry

const shown = ref<Shown | null>(null)
const notes = ref<string | null>(null)
const code = ref<Shown | null>(null)
const recoveryCodes = ref<RecoveryCodeView[] | null>(null)
function reveal(what: 'secret' | 'notes' | 'code' | 'recoveryCodes') {
  const { values, view } = chosen.value!
  if (what === 'notes') {
    notes.value = values.notes
  }
  else if (what === 'recoveryCodes') {
    recoveryCodes.value = values.recoveryCodes.split('\n').map((text, i) => ({
      id: String(i),
      text,
      used: i === 1,
    }))
  }
  else if (what === 'code') {
    code.value = { code: '482913', until: Date.now() + 17_000 }
  }
  else {
    shown.value = view.kind === 'code'
      ? { code: '482913', until: Date.now() + 17_000 }
      : { text: values.secret }
  }
}
function hide(what: 'secret' | 'notes' | 'code' | 'recoveryCodes') {
  if (what === 'notes')
    notes.value = null
  else if (what === 'code')
    code.value = null
  else if (what === 'recoveryCodes')
    recoveryCodes.value = null
  else
    shown.value = null
}
async function edit(entry: Entry | null, changes: FormChanges = {}) {
  await go(() => {})
  editing.value = { entry, kind: entry?.view.kind ?? shows.value as EntryType, changes }
  tries.value++
}
function trash(id: string) {
  const { view } = entries.value.find(entry => entry.view.id === id)!
  view.inTrashSince = Date.now()
  toast(`Moved ${view.name} to the trash`, {
    label: 'Undo',
    run: async () => {
      restore(id)
      await nextTick()
      frame.value!.focusMain()
    },
  })
}
function restore(id: string) {
  const { view } = entries.value.find(entry => entry.view.id === id)!
  view.inTrashSince = null
  if (view.kind === shows.value)
    chosenId.value = id
}

// Saving

const saving = ref(false)
const problem = ref<{ text: string } | null>(null)
const errors = ref<Partial<Record<keyof FormValues, string>>>({})
const elsewhere = ref(false)
const gone = ref(false)
const where = ref<'trash' | 'erased'>('trash')
const unsaved = ref<FormChanges>({})
const picks = ref<object>({})

const formValues = computed<FormValues>(() => {
  const entry = editing.value?.entry
  return entry
    ? {
        ...entry.values,
        secret: '',
        notes: '',
        recoveryCodes: '',
      }
    : newValues()
})
async function save(changes: FormChanges) {
  unsaved.value = changes
  const how = nextSave
  nextSave = null
  saving.value = true
  problem.value = null
  await new Promise(resolve => setTimeout(resolve, how === 'slow'
    ? 1500
    : 30))
  if (!how || how === 'slow') {
    const to = editing.value!
    const { copied = [], secretCopied: _, ...values } = changes
    saving.value = false
    editing.value = undefined
    if (to.entry) {
      if (to.kind === 'password')
        addVersions(to.entry, copied, values.secret)
      Object.assign(to.entry.values, values)
      const { name, account, icon, hue, websites, expiresOn } = to.entry.values
      Object.assign(to.entry.view, {
        name,
        account,
        icon,
        hue,
        websites,
        expiresOn,
      })
    }
    else {
      add(to.kind, values)
    }
    toast(`Saved ${changes.name ?? to.entry?.view.name}`)
    return
  }
  saving.value = false
  if (how === 'full')
    problem.value = { text: 'There’s no space left on this device. Keep this tab open while you free space.' }
  else if (how === 'key')
    errors.value = { secret: 'That key doesn’t look right. It has only letters and the digits 2 to 7.' }
  else if (how === 'changed')
    elsewhere.value = true
  else
    [where.value, gone.value] = [how as 'trash' | 'erased', true]
}
/** The final password is the newest, also if it is still the saved one. */
function addVersions({ values, versions: [group] }: Entry, copied: string[], secret?: string) {
  const texts = copied.length || secret !== undefined
    ? [...copied, secret ?? values.secret]
    : []
  group!.versions = [
    ...texts.map(text => data.version(text, 0, 'Laptop')).reverse(),
    ...group!.versions,
  ].map((version, i) => ({ ...version, current: i === 0 }))
}
function add(kind: EntryType, changes: Partial<FormValues>) {
  const values = {
    ...newValues(),
    ...changes,
  }
  const id = data.newId()
  entries.value.push({
    vault: vault.value,
    values,
    versions: [],
    view: {
      id,
      kind,
      ...values,
      inTrashSince: null,
      conflicts: [],
      canEdit: true,
      locked: false,
      partlyLocked: false,
      sealed: [],
      changed: {
        at: Date.now(),
        device: 'Laptop',
      },
    },
  })
  chosenId.value = id
}
function pick(given: object) {
  picks.value = given
  elsewhere.value = false
  save(unsaved.value)
}

// A code for the form. `several` gives two, and every other link that does not begin as it should is refused.

const scans = ref(false)
const scansFrom = ref<'picture' | 'link'>('picture')
const scanProblem = ref<'notLink' | null>(null)
const codes = ref<FoundCode[]>([])
function read(link: string) {
  scanProblem.value = null
  if (link === 'several') {
    codes.value = ['Shop', 'Bank'].map(name => ({
      name,
      account: 'alex',
      part: null,
      problem: null,
    }))
  }
  else if (link.startsWith('otpauth://')) {
    take()
  }
  else {
    scanProblem.value = 'notLink'
  }
}
function take(at = 0) {
  scans.value = false
  form.value!.take({
    name: codes.value[at]?.name ?? 'From a link',
    account: 'alex',
    secret: 'ABCDEFGH',
    algorithm: 'sha256',
    digits: 8,
    period: 60,
    websites: [
      { address: 'https://shop.example', subdomains: false },
    ],
  })
  codes.value = []
}

// Moving

const moving = ref(false)
function move(to: number) {
  chosen.value!.vault = to
  moving.value = false
  toast('Moved')
}

// Versions

const version = ref<{ field: HistoryField, id: string, text: string } | null>(null)
const versionsOf = (field: HistoryField) => chosen.value!.versions.find(group => group.field === field)!
function revealVersion(field: HistoryField, id: string) {
  version.value = { field, id, text: versionsOf(field).versions.find(one => one.id === id)!.text }
}
function choose(field: HistoryField, id: string) {
  const group = versionsOf(field)
  const one = group.versions.find(version => version.id === id)!
  if (one.current) {
    one.conflicting = false
  }
  else {
    group.versions.unshift({
      ...one,
      id: data.newId(),
      at: Date.now(),
      device: 'Laptop',
      current: true,
    })
  }
  group.versions = group.versions.map((version, i) => ({ ...version, current: i === 0, conflicting: false }))
  chosen.value!.view.conflicts = []
  toast('Saved')
}
function clear(field: HistoryField) {
  const group = versionsOf(field)
  group.versions = group.versions.filter(({ current, conflicting }) => current || conflicting)
}

function erase(ids: string[]) {
  entries.value = entries.value.filter(({ view }) => !ids.includes(view.id))
  toast(`Erased ${ids.length}`)
}
async function openDraft(id: string) {
  const github = live.value.find(({ view }) => view.kind === 'password')!
  await go(() => {
    shows.value = 'password'
    chosenId.value = github.view.id
  })
  await nextTick()
  await edit(github, kept ?? { secret: 'typed-before-it-locked', notes: 'Changed on Sunday' })
  dropDraft(id)
}
function dropDraft(id: string) {
  drafts.value = drafts.value.filter(draft => draft.id !== id)
}

function copy(done?: () => void) {
  toast('Copied')
  done?.()
}

/** Like `websiteAddress` of the core, roughly. */
function websiteAddress(text: string): string | null {
  const url = URL.parse(/:\/\//.test(text)
    ? text
    : `https://${text.trim()}`)
  return url?.protocol === 'https:' && /\.[a-z]/.test(url.hostname)
    ? url.origin
    : null
}
const canCoverSubdomains = async (website: string) => !website.endsWith('github.io')
</script>

<template>
  <PageParts>
    <!-- What the events gave, for the tests -->
    <output id="given" hidden>{{ JSON.stringify({ save: unsaved, change: draft, picks, byHand }) }}</output>
    <VaultFrame ref="frame" :vaults="vaults" :current="vault" :shows="shows" :counts="counts" :front="front" @vault="toVault" @show="show" @lock="lock" @backup="toast('Not here')" @back="toList">
      <template #notice>
        <TrashDue v-if="current.open && due.length && !isDueHidden" :number="due.length" @review="show('trash')" @later="isDueHidden = true" />
        <DraftFound v-if="current.open && drafts.length && !editing" :drafts="drafts" @open="openDraft" @discard="dropDraft" />
      </template>
      <template v-if="current.open && (isNarrow || !editing && !versionsOpen) && shows !== 'trash' && shows !== 'settings'" #list="{ notices }">
        <EntryList v-model:query="query" :entries="list.map(({ view }) => view)" :kind="shows" :opened="isNarrow ? undefined : chosen?.view.id ?? null" :has-pages="isNarrow" :outcome="outcome" @open="id => chosenId = id" @copy="id => outcome = { id, type: 'copied', until: null }">
          <template #top>
            <component :is="notices" v-if="notices && !query" />
          </template>
          <template #beside>
            <IconButton id="add" label="Add an entry" @click="edit(null)">
              <Plus />
            </IconButton>
          </template>
        </EntryList>
      </template>

      <LockScreen v-if="!current.open" v-model:lock-after="lockAfter" :vaults="vaults" :current="vault" @unlock="unlock" @switch="toVault" @recover="toast('Not here')" />
      <EntryForm
        v-else-if="editing"
        ref="form"
        :key="tries"
        v-model:vault="vault"
        :kind="editing.kind"
        :entry="editing.entry?.view"
        :values="formValues"
        :changes="editing.changes"
        :vaults="vaults"
        :errors="errors"
        :problem="problem"
        :saving="saving"
        :website-address="websiteAddress"
        :can-cover-subdomains="canCoverSubdomains"
        @save="save"
        @change="changes => draft = changes"
        @copied="byHand++"
        @close="editing = undefined"
        @show="(what, done) => done(editing!.entry!.values[what])"
        @copy="(_, done) => copy(done)"
        @scan="from => [scansFrom, scans] = [from, true]"
        @versions="go(() => versionsOpen = true)"
        @move="go(() => moving = true)"
        @trash="go(() => trash(chosen!.view.id))"
      />
      <Trash v-else-if="shows === 'trash'" :entries="inTrash" :due="due" :drafts="trashDrafts" @restore="restore" @erase="erase" />
      <p v-else-if="shows === 'settings'" class="p-5">
        They are on a page of their own.
      </p>
      <EarlierVersions
        v-else-if="versionsOpen && chosen"
        :entry="chosen.view"
        :fields="chosen.versions"
        :shown="version"
        @show="revealVersion"
        @hide="version = null"
        @copy="copy()"
        @choose="choose"
        @clear="clear"
        @close="versionsOpen = false"
      />
      <EntryDetail
        v-else-if="chosen"
        :key="chosen.view.id"
        :entry="chosen.view"
        :shown="shown"
        :notes="notes"
        :code="code"
        :recovery-codes="recoveryCodes"
        movable
        @move="moving = true"
        @copy="copy()"
        @copy-recovery-code="copy()"
        @mark-recovery-code="(id, used) => recoveryCodes = recoveryCodes!.map(code => code.id === id ? { ...code, used } : code)"
        @show="reveal"
        @hide="hide"
        @edit="edit(chosen)"
        @versions="versionsOpen = true"
        @lock="setLock(chosen, true)"
        @remove-lock="setLock(chosen, false)"
        @trash="trash(chosen.view.id)"
      />
      <p v-else class="p-5 text-muted-foreground">
        Nothing here yet.
      </p>
    </VaultFrame>
    <CodeFrom v-model:open="scans" :from="scansFrom" :problem="codes.length ? null : scanProblem" :codes="codes" @link="read" @pick="take" />
    <MoveEntry v-if="chosen" v-model:open="moving" :entry="chosen.view" :vaults="vaults" :from="vault" @move="move" />
    <ChangedElsewhere v-if="editing" v-model:open="elsewhere" :name="editing.entry?.view.name ?? ''" :kind="editing.kind" :fields="data.changedElsewhere" @pick="pick" />
    <EntryGone v-model:open="gone" :name="editing?.entry?.view.name ?? ''" :where="where" @restore="save(unsaved)" @save-as-new="save(unsaved)" />
  </PageParts>
</template>
