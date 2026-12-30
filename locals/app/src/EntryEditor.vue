<script setup lang="ts">
import type { ChangedField, FormChanges, FormValues, Problem, VaultView } from '@local/ui'
import type { FormResult, OpenForm } from './drafts'
import type { Editing } from './useForm'
import type { Vaults } from './vault/client'
import { t } from '@local/locales'
import { ChangedElsewhere, EntryForm, EntryGone, Notice, toast } from '@local/ui'
import { websiteAddress } from '@y3p/core'
import { defineAsyncComponent, ref, shallowRef, useTemplateRef } from 'vue'
import { planClearing } from './clipboard'
import { canCoverSubdomains } from './fill/match'
import { secretFields } from './useEntries'
import { codeOf } from './vault/protocol'
import { errorText, notKept, secretText } from './vault/texts'

/** The form of the popup and of the full page. Give it `editing.key` as `key`. */
const { vaults, editing, saved } = defineProps<{
  vaults: Vaults
  own: VaultView[]
  editing: Editing
  inPopup?: boolean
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

const { form, entry, changes: before } = editing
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
/** What the last click on Save gave */
let given: FormChanges = {}

async function finish(saving: Promise<FormResult>) {
  problem.value = null
  errors.value = {}
  try {
    const result = await saving
    switch (result.type) {
      case 'saved':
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
    // Otherwise the vault was locked, and offers the draft later.
    if (form.begin.value) {
      problem.value = {
        text: errorText(codeOf(error)),
      }
    }
  }
}
function save(changes: FormChanges, gone?: 'restore' | 'new') {
  given = changes
  return finish(form.save(changes, gone))
}
function pick(picks: Parameters<OpenForm['pick']>[0]) {
  asksWhich.value = false
  return finish(form.pick(picks))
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

async function show(what: 'secret' | 'notes', done: (text: string) => void) {
  try {
    const found = await vaults.run(form.vault, 'secret', form.entry!, what === 'notes'
      ? 'notes'
      : secretFields[form.kind])
    if (form.begin.value && 'text' in found)
      done(found.text)
  }
  catch (error) {
    if (!form.begin.value)
      return
    const code = codeOf(error)
    if (code === 'NotFound')
      done('')
    else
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
    </Notice>
    <EntryForm
      ref="fields"
      :kind="form.kind"
      :entry="entry"
      :values="values"
      :changes="before"
      :vaults="own"
      :vault="form.vault"
      :errors="errors"
      :problem="problem"
      :saving="isSaving"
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
