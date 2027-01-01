<script setup lang="ts">
import type { ChangedField, EntryView, FormChanges, FormValues, Problem, VaultView } from '@local/ui'
import type { FormResult, OpenForm } from './drafts'
import type { Editing } from './useForm'
import type { Locked } from './useLocked'
import { t } from '@local/locales'
import { Button, ChangedElsewhere, EntryForm, EntryGone, Notice, toast, unreadableText } from '@local/ui'
import { websiteAddress } from '@y3p/core'
import { defineAsyncComponent, ref, shallowRef, useTemplateRef } from 'vue'
import { planClearing } from './clipboard'
import { canCoverSubdomains } from './fill/match'
import { secretFields } from './useEntries'
import { codeOf } from './vault/protocol'
import { errorText, notKept, secretText } from './vault/texts'

/** The form of the popup and of the full page. Give it `editing.key` as `key`. */
const { locked, editing, saved, generateFor } = defineProps<{
  locked: Locked
  own: VaultView[]
  editing: Editing
  /** The other entries of the same account */
  companions?: readonly EntryView[]
  inPopup?: boolean
  generateFor?: string
  /** Not an event: when this is called, the form is gone already. */
  saved: (id: string | null, form: OpenForm) => void
}>()
defineEmits<{
  vault: [number: number]
  close: []
  /** What the user wants to do with the entry. The page waits for `leave()` first. */
  act: [what: 'versions' | 'move' | 'trash']
  /** Only in the popup, for a new entry: to the camera on the full page. What was typed stays as a draft. */
  camera: [number: number]
}>()

const { form, entry, owner, changes } = editing
const generating = !!generateFor && form.entry === null && form.kind === 'password'
const before = generating
  ? {
      ...changes,
      name: new URL(generateFor).hostname,
      websites: [
        { address: generateFor, subdomains: false },
      ],
    }
  : changes
const { values } = form.begin.value!
const { isSaving, isKept } = form

const fields = useTemplateRef('fields')
defineExpose({
  leave: () => fields.value!.leave(),
})

// Saving

const problem = ref<Problem | null>(null)
const errors = shallowRef<Partial<Record<keyof FormValues, string>>>({})
const elsewhere = shallowRef<ChangedField[]>([])
const asksWhich = ref(false)
const where = ref<'trash' | 'erased'>('trash')
const isGone = ref(false)
/** With the question for the extra lock: until it is saved or not, the form is not done with it. */
const isFinishing = ref(false)
/** What the last click on Save gave */
let given: FormChanges = {}

/** Asks the user if it needs the key of the entry, which the form then has until it is closed. */
function withLock<T>(run: () => Promise<T>): Promise<T> {
  return form.entry === null
    ? run()
    : locked.withKey(form.vault, { entry: form.entry, keeps: owner }, run)
}

async function finish(save: () => Promise<FormResult>, asNew = false) {
  problem.value = null
  errors.value = {}
  isFinishing.value = true
  try {
    // A new entry gets the lock of the old one too, and nobody knows its id yet.
    const result = await (asNew
      ? locked.withAll([form.vault], { entry: form.entry! }, save)
      : withLock(save))
    switch (result.type) {
      case 'saved':
        locked.tell(form.vault, result.id, result.unsealed)
        return saved(result.id, form)
      case 'changedElsewhere':
        elsewhere.value = result.fields
        asksWhich.value = true
        break
      case 'entryGone':
        where.value = result.where
        isGone.value = true
        break
      case 'wrongSecret':
        errors.value = {
          secret: secretText(form.kind, result.why),
        }
    }
  }
  catch (error) {
    const code = codeOf(error)
    // Otherwise the vault was locked, and offers the draft later.
    if (form.begin.value && code !== 'GivenUp') {
      problem.value = {
        text: errorText(code),
      }
    }
  }
  finally {
    // As with `isSaving`: a form that is gone was saved.
    if (form.begin.value)
      isFinishing.value = false
  }
}
/** After that failed. With the extra lock, it can lack only the key. */
async function keep() {
  try {
    await withLock(() => form.keep())
  }
  catch (error) {
    const code = codeOf(error)
    if (form.begin.value && code !== 'GivenUp')
      toast(errorText(code))
  }
}
function save(changes: FormChanges, gone?: 'restore' | 'new') {
  given = changes
  return finish(() => form.save(changes, gone), gone === 'new')
}
function pick(picks: Parameters<OpenForm['pick']>[0]) {
  asksWhich.value = false
  return finish(() => form.pick(picks))
}

// The setup key, from a picture or a link

const ReadCode = defineAsyncComponent(() => import('./ReadCode.vue'))
/** It is loaded when it is needed first. */
const readsFrom = ref<'picture' | 'link'>()
const isReading = ref(false)
function scan(from: 'picture' | 'link') {
  readsFrom.value = from
  isReading.value = true
}

// Secrets

async function show(what: 'secret' | 'notes' | 'recoveryCodes', done: (text: string, settings?: Pick<FormValues, 'algorithm' | 'digits' | 'period'>) => void) {
  try {
    const { text, settings } = await withLock(() => form.show(what))
    done(text ?? '', settings)
    if (text === null) {
      errors.value = {
        [what]: unreadableText(({
          secret: secretFields[form.kind],
          notes: 'notes',
          recoveryCodes: 'siteRecoveryCodes',
        } as const)[what], entry?.name ?? '').title,
      }
    }
  }
  catch (error) {
    const code = codeOf(error)
    if (form.begin.value && code !== 'GivenUp')
      toast(errorText(code))
  }
}
async function copy(password: string, done: () => void) {
  const isCopied = await form.copy(password)
  if (isCopied)
    done()
  if (isCopied || form.begin.value)
    toast(t(isCopied ? 'entry.copied' : 'entry.copyFailed', { kind: 'password' }))
}
</script>

<template>
  <div class="min-h-0 flex flex-1 flex-col overflow-y-auto">
    <Notice v-if="!isKept" warning :title="t('form.notKept')" class="m-2.5">
      {{ notKept() }}
      <template #actions>
        <Button kind="quiet" @click="keep">
          {{ t('common.tryAgain') }}
        </Button>
      </template>
    </Notice>
    <EntryForm
      ref="fields"
      :kind="form.kind"
      :entry="entry"
      :companions="companions"
      :values="values"
      :changes="before"
      :generate="generating"
      :vaults="own"
      :vault="form.vault"
      :errors="errors"
      :problem="problem"
      :saving="isSaving || isFinishing"
      :gone="editing.isGone()"
      :in-popup="inPopup"
      :website-address="websiteAddress"
      :can-cover-subdomains="canCoverSubdomains"
      @change="editing.change"
      @save="changes => save(changes)"
      @close="$emit('close')"
      @update:vault="number => $emit('vault', number)"
      @show="show"
      @copy="copy"
      @copied="planClearing().catch(() => {})"
      @scan="scan"
      @versions="$emit('act', 'versions')"
      @move="$emit('act', 'move')"
      @trash="$emit('act', 'trash')"
    />
    <ReadCode
      v-if="readsFrom" v-model:open="isReading" :from="readsFrom"
      :in-popup="inPopup" :no-camera="inPopup && form.entry !== null" @camera="$emit('camera', form.vault)" @read="changes => fields!.take(changes)"
    />
    <ChangedElsewhere v-model:open="asksWhich" :name="entry?.name ?? ''" :kind="form.kind" :fields="elsewhere" @pick="pick" />
    <EntryGone v-model:open="isGone" :name="entry?.name ?? ''" :where="where" @restore="save(given, 'restore')" @save-as-new="save(given, 'new')" />
  </div>
</template>
