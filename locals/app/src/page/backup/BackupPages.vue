<script setup lang="ts">
import type { Backup } from '../../useBackup'
import type { Keys } from '../../useKeys'
import type { Locked } from '../../useLocked'
import type { Vaults } from '../../vault/client'
import { t } from '@local/locales'
import { Button, CompareCopies, EarlierCopies, ExportBackup, momentText, OpenAsSeparate, OpenBackup, PlainExport, RestoreHere, Sheet, SkipExport, vaultName } from '@local/ui'
import { computed, ref, useTemplateRef } from 'vue'
import { deviceName } from '../device'
import ScanKit from '../ScanKit.vue'
import ReadOnlyBackup from './ReadOnlyBackup.vue'
import SettledCopies from './SettledCopies.vue'
import { kitOf } from './texts'

/** The page of `backup.step`. */
const { backup, vaults, keys } = defineProps<{ backup: Backup, vaults: Vaults, keys: Keys, locked: Locked }>()
const { step, working, problem, compareProblem, shown } = backup

const canCheck = 'showSaveFilePicker' in window

const number = computed(() => {
  const now = step.value
  if (now?.type === 'done')
    return now.done.number
  return now && 'number' in now
    ? now.number
    : null
})
const view = computed(() => vaults.views.value.find(vault => vault.number === number.value))
const name = computed(() => vaultName(view.value ?? { number: number.value ?? 0, name: null }))

/** Only one that the user has confirmed */
const kit = computed(() => {
  const { backup } = view.value ?? {}
  return number.value !== null && backup && (backup.state !== 'none' || backup.kitSaved)
    ? vaults.kit(number.value).value
    : null
})
const entries = computed(() => number.value === null
  ? 0
  : vaults.entries(number.value).value.filter(({ inTrashSince }) => inTrashSince === null).length)

const fileName = computed(() => {
  const now = step.value
  if (now?.type !== 'open' || !now.file)
    return null
  return now.earlierFrom === undefined
    ? now.file.name
    : t('backup.earlierFrom', {
        date: momentText(now.earlierFrom),
      })
})

const input = useTemplateRef('input')
function choose() {
  const [file] = input.value!.files!
  // So that the same file can be chosen again
  input.value!.value = ''
  if (file) {
    void (step.value?.type === 'export'
      ? backup.checkExport
      : backup.choose)(file)
  }
}
/** The user scans the kit for the file, instead of typing its code. */
const isScanning = ref(false)
function takeKit(kit: Uint8Array) {
  isScanning.value = false
  void backup.tryKit(kit)
}
function openSeparately() {
  if (step.value?.type !== 'compare' || !(step.value.source instanceof Blob))
    return
  const { number, source, comparison } = step.value
  backup.leave()
  keys.startSeparate(number, source, comparison)
}
function copyAll(options: { name: string, password: string, withTrash: boolean }) {
  void backup.copyAll(options, (preview, { number, ...made }) => keys.showCopied(preview, {
    ...made,
    number,
    name: options.name,
    mark: null,
  }))
}
function cancelCompare() {
  if (step.value?.type === 'compare' && step.value.kind === 'earlier')
    void backup.showCopies(step.value.number)
  else
    backup.leave()
}
</script>

<template>
  <ScanKit v-if="step?.type === 'open' && isScanning" :key="step.round" :context="t('start.restore')" @kit="takeKit" @back="isScanning = false" />
  <template v-else-if="step?.type === 'open'">
    <!-- Without `accept`: Safari on a phone would not let the user choose a file of a type that it does not know. -->
    <input ref="input" type="file" hidden @change="choose">
    <OpenBackup
      :key="step.round"
      :file="fileName"
      :kit-id="step.file && kitOf(step.file.name)"
      :strict="step.strict"
      :earlier="step.earlierFrom !== undefined"
      :working="working"
      :problem="step.problem"
      @choose="input!.click()"
      @scan="isScanning = true"
      @kit="backup.tryKit"
      @password="backup.tryPassword"
      @another-kit="backup.anotherKit"
      @cancel="backup.leave"
    />
  </template>
  <RestoreHere
    v-else-if="step?.type === 'restore'"
    :vault="step.preview.vault"
    :saved-at="step.preview.savedAt"
    :counts="step.preview.counts"
    :device="deviceName()"
    :needs-password="step.preview.needsPassword"
    :working="working"
    :problem="problem"
    @restore="backup.restore"
    @cancel="backup.leave"
  />
  <OpenAsSeparate
    v-else-if="step?.type === 'readOnly' && step.isCopying"
    :vault="step.preview.vault"
    alone
    :saved-at="step.preview.savedAt"
    :counts="step.preview.contents.counts"
    :trash="step.preview.contents.trash"
    :working="working"
    :problem="problem"
    @create="copyAll"
    @cancel="backup.showCopying(false)"
  />
  <ReadOnlyBackup v-else-if="step?.type === 'readOnly'" :preview="step.preview" :kit="step.kit" :locked="locked" @copy-all="backup.showCopying(true)" @close="backup.leave" />
  <Sheet v-else-if="step?.type === 'removed'" :title="t('backup.removedTitle')" :context="t('backup.context', { vault: name })">
    <p>
      {{ t('backup.removedAbout', { vault: name }) }}
    </p>
    <template #actions>
      <Button :loading="keys.working.value" @click="keys.putBack(step.number, step.file)">
        {{ t('common.putBack') }}
      </Button>
      <Button kind="quiet" :disabled="keys.working.value" @click="backup.leave">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>
  <CompareCopies
    v-else-if="step?.type === 'compare'"
    :vault="name"
    :copy="{ kind: step.kind, at: step.comparison.at, needsNewerVersion: step.comparison.needsNewerVersion, hasUnknown: step.comparison.hasUnknown }"
    :differences="step.comparison.differences"
    :shown="shown"
    :working="working"
    :problem="compareProblem"
    @show="backup.reveal"
    @hide="backup.hide"
    @save="backup.bringBack"
    @separate="openSeparately"
    @cancel="cancelCompare"
  />
  <EarlierCopies
    v-else-if="step?.type === 'copies'"
    :vault="name"
    :copies="step.copies"
    @compare="id => backup.compare(number!, id, 'earlier')"
    @back="backup.leave"
  />
  <SkipExport v-else-if="step?.type === 'export' && step.isSkipping" :vault="name" @back="backup.startExport(step.number)" @skip="backup.skipExport(true)" />
  <template v-else-if="step?.type === 'export'">
    <input ref="input" type="file" hidden @change="choose">
    <ExportBackup
      :vault="name"
      :entries="entries"
      :kit="kit"
      :can-check="canCheck"
      :working="working"
      :problem="problem"
      :result="step.result"
      @choose="input!.click()"
      @export="backup.exportNow"
      @kit="keys.startKitForExport(step.number)"
      @add="backup.leaveHome(), backup.leave()"
      @skip="backup.skipExport()"
      @done="backup.leave"
    />
  </template>
  <PlainExport
    v-else-if="step?.type === 'plain'"
    :vault="name"
    :parts="step.parts"
    :format="step.format"
    :working="working"
    :problem="problem"
    :result="step.result"
    @check="backup.checkPlain"
    @save="backup.savePlain"
    @backup="backup.startExport(step.number)"
    @done="backup.leave"
  />
  <SettledCopies v-else-if="step?.type === 'done'" :vault="name" :done="step.done" @compare="backup.compareOther(step.done)" @close="backup.leave" />
</template>
