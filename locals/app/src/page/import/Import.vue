<script setup lang="ts">
import type { FileSource, VaultView } from '@local/ui'
import type { EntryType } from '@y3p/core'
import type { Forms } from '../../drafts'
import type { PictureState } from '../../useImport'
import type { SavedCode } from '../../useNewCode'
import type { Vaults } from '../../vault/client'
import { t } from '@local/locales'
import { Camera, DrawBox, hasOthers, ImportDone, ImportFile, ImportPassword, ImportReview, ImportSources, PickCode, ScannedCode, vaultName } from '@local/ui'
import { computed, useTemplateRef, watch } from 'vue'
import { useImport } from '../../useImport'

/** An import into one vault, and what a popup handed over. Another vault gets a new one. */
const { vaults, forms, vault, picture, starts } = defineProps<{
  vaults: Vaults
  forms: Forms
  vault: VaultView
  picture: PictureState | null
  /** Where the import begins. `null`: there is only the picture. */
  starts: 'sources' | 'camera' | null
}>()
const emit = defineEmits<{
  pictureDone: []
  saved: [code: SavedCode]
  /** Entries are in the vault now. */
  added: [passwords: boolean]
  /** The list with what was added. `close` follows. */
  open: [kind: EntryType]
  close: []
  export: []
}>()

const list = useTemplateRef('list')
const work = useImport({
  vaults,
  forms,
  number: vault.number,
  picture: () => picture,
  pictureDone: () => emit('pictureDone'),
  chosen: () => list.value?.chosen,
  saved: code => emit('saved', code),
  close: () => emit('close'),
})
const { state, parts, code } = work
const { form } = code
if (starts === 'camera')
  work.choose('codes')
else if (starts)
  work.begin()
watch(() => state.step === 'done' && state.added.length > 0, is => is && emit('added', hasOthers(state.rows)))

const into = computed(() => vaultName(vault))
const context = computed(() => t('import.into', { vault: into.value }))
const writable = computed(() => vaults.views.value.filter(({ open, readOnly, removed }) => open && !readOnly && !removed))
const showsBox = computed(() => picture !== null && (picture.state !== 'here' || picture.purpose === 'box'))
</script>

<template>
  <div v-if="form" class="mx-auto w-fit">
    <ScannedCode
      :vault="form.vault"
      :values="code.values.value"
      :vaults="writable"
      :saving="code.state.saving"
      :failed="code.state.failed"
      @update:vault="code.moveTo"
      @update:values="code.change"
      @save="code.save"
      @cancel="code.cancel"
    />
  </div>
  <PickCode v-else-if="state.codes.length" :codes="state.codes" :context="context" @pick="work.pick" @cancel="work.cancelPick" />
  <DrawBox
    v-else-if="showsBox"
    :into="into"
    :picture="state.bitmap"
    :gone="work.isGone.value"
    :reading="state.reading"
    :problem="state.boxProblem"
    @read="work.readBox"
    @cancel="work.closeBox"
  />
  <ImportSources v-else-if="state.step === 'sources'" :into="into" @choose="work.choose" @cancel="work.cancel" />
  <Camera
    v-else-if="state.step === 'camera'"
    :what="state.source === 'google' ? 'google' : 'codes'"
    :context="context"
    :state="state.camera"
    :stream="state.stream"
    :parts="parts"
    :reading="state.reading"
    :problem="state.problem"
    @start="work.startCamera"
    @stop="work.stopCamera"
    @picture="work.openPicture"
    @link="work.openLink"
    @restart="work.restart"
    @review="work.reviewParts"
    @back="work.back"
  />
  <ImportFile
    v-else-if="state.step === 'file'"
    :into="into"
    :source="state.source as FileSource"
    :reading="state.reading"
    :problem="state.problem"
    @file="work.openFile"
    @back="work.back"
  />
  <ImportPassword
    v-else-if="state.step === 'password'"
    :into="into"
    :file="state.fileName"
    :opening="state.reading"
    :wrong="state.wrongPassword"
    @open="work.openWith"
    @back="work.back"
  />
  <ImportReview
    v-else-if="state.step === 'review'"
    ref="list"
    :key="state.list"
    :into="into"
    :source="state.source"
    :rows="state.rows"
    :parts="parts"
    :unread="state.unread"
    :locked="state.locked"
    :trying="state.reading"
    :wrong="state.wrongPassword"
    :saving="state.saving"
    :problem="state.saveProblem ? { text: state.saveProblem() } : null"
    @import="work.add"
    @restore="work.restore"
    @password="work.tryPassword"
    @scan="work.scanMore"
    @cancel="work.cancel"
  />
  <ImportDone
    v-else-if="state.step === 'done'"
    :into="into"
    :rows="state.rows"
    :added="state.added"
    :parts="parts"
    :backed-up="vault.backup.state === 'fine'"
    :unread="state.unread"
    @export="$emit('export')"
    @open="$emit('open', $event), work.cancel()"
    @scan="work.scanMore()"
  />
</template>
