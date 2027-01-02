<script setup lang="ts">
import type { EntryView } from '@local/ui'
import type { EntryType } from '@y3p/core'
import type { Component } from 'vue'
import type { ReceivePictures } from '../useImport'
import type { KeysStep } from '../useKeys'
import type { SavedCode } from '../useNewCode'
import type { SyncStep } from '../useSync'
import type { Unlocked } from '../useUnlock'
import type { Vaults } from '../vault/client'
import type { SettingsSection } from './settings/section'
import type { WebNotices } from './web'
import { t } from '@local/locales'
import { AddEntry, Button, CanDelete, Dialog, DraftFound, EarlierVersions, EmptyVault, EntryDetail, EntryList, LockScreen, MoveEntry, Notice, outcomeText, PageParts, Problems, RecoverVault, sentences, toast, Trash, TrashDue, UpdateReady, useNarrow, VaultFrame, vaultName } from '@local/ui'
import { computed, defineAsyncComponent, nextTick, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { copy as copyText } from '../clipboard'
import { openForms } from '../drafts'
import EntryEditor from '../EntryEditor.vue'
import Locked from '../Locked.vue'
import { platform } from '../platform'
import { useCompanions } from '../site-passkeys/useCompanions'
import Stopped from '../Stopped.vue'
import { useAllCodes } from '../useAllCodes'
import { useBackup } from '../useBackup'
import { useEntries } from '../useEntries'
import { useForm } from '../useForm'
import { usePictures } from '../useImport'
import { useKeys } from '../useKeys'
import { useLocked } from '../useLocked'
import { useMove } from '../useMove'
import { useProblems } from '../useProblems'
import { useSync } from '../useSync'
import { useErasing, useTrash } from '../useTrash'
import { useUnlock } from '../useUnlock'
import { useVaults } from '../useVaults'
import { useVersions } from '../useVersions'
import { codeOf } from '../vault/protocol'
import { entryGone, errorText } from '../vault/texts'
import { useBack } from './back'
import BackupHome from './backup/BackupHome.vue'
import BackupPages from './backup/BackupPages.vue'
import FirstRun from './FirstRun.vue'
import KeysPages from './KeysPages.vue'
import { readPlace, readWish, writePlace } from './place'
import { renewWhenLocked } from './renew'
import ResetPassword from './ResetPassword.vue'
import ScanKit from './ScanKit.vue'
import SettingsPage from './settings/SettingsPage.vue'
import SyncPages from './SyncPages.vue'
import { keepNewVaults, missingCopy } from './web'

const { vaults, receivePictures, web } = defineProps<{
  vaults: Vaults
  /** Only of an app that fills: its page of the settings, which gets `vaults` */
  filling?: Component
  /** Optional site passkey switch on the welcome page. */
  everywhere?: Component
  /** The same with a popup that scans web pages */
  receivePictures?: ReceivePictures
  /** Only of the web app: its notices */
  web?: WebNotices
}>()

const start = readPlace(location.hash)
const wish = readWish(location.hash)
const { own, listed: allVaults, current, entries, hasNone, isSlow, use, show, lock } = useVaults(vaults, start?.vault ?? wish?.vault)
const problems = useProblems(vaults, current)
/** Asks for what opens the extra lock of an entry. */
const locked = useLocked(vaults)
const { ofDevice, isStopped, listed } = problems
/** The vault that was opened with a normal kit */
const needsPassword = ref<number | null>(null)
/** How many tries to unlock have not ended here */
const tries = ref(0)
/** A page about keys or vaults, in front of everything but one about backups */
const keysStep = shallowRef<KeysStep | null>(null)
/** The same for sync */
const syncStep = shallowRef<SyncStep | null>(null)
const backup = useBackup(vaults, locked, current, problems, computed(() => tries.value > 0 || needsPassword.value !== null || keysStep.value !== null || syncStep.value !== null), use)
const { step: backupStep, waiting, taking, isHome } = backup
const { state: unlocking, withPassword, withPasskey, withKit, withScanned, offerEveryTime, giveUp, hasPicked } = useUnlock(vaults, current, problems.isOnlyHere, { openCopy: backup.openCopy })
/** The user types a kit code. */
const isRecovering = ref(false)
/** From the kit, instead */
const isScanning = ref(false)

// The list

const kind = ref<EntryType>('code')
const query = ref('')
const entryId = ref<string | null>(null)
const allCodes = useAllCodes(vaults, current, entries)
const inSettings = ref(false)
/** The locked vault that the user wants to import into, from the settings */
const importInto = ref<number | null>(null)
const inTrash = ref(false)
/** Kept while a page about backups stands in front of the settings */
const section = ref<SettingsSection>('look')
// It asks to open the vault, and the settings would hide the lock screen.
watch(waiting, now => now && !current.value?.open && (inSettings.value = false), { flush: 'post' })

// A missing vault can fall back to another. The rest of its address belongs only to the one requested.
watch(current, (vault) => {
  if (vault?.number === start?.vault)
    entryId.value = start?.entry ?? null
  if (!vault || vault.number !== wish?.vault)
    return
  if (wish.what === 'backup') {
    backup.showHome()
  }
  else if (wish.what === 'sync') {
    section.value = 'sync'
    inSettings.value = vault.open
  }
  else if (wish.what === 'camera') {
    startImport('camera')
  }
  else if (!vault.open) {
    isRecovering.value = true
    // A link cannot authorize sharing a key. Confirm the interval here.
    offerEveryTime()
  }
}, { once: true })

const live = computed(() => entries.value.filter(({ inTrashSince }) => inTrashSince === null))
const entry = computed((): EntryView | null => live.value.find(({ id }) => id === entryId.value) ?? null)
const isOpen = computed(() => !!current.value?.open)
const count = (kind: EntryType) => live.value.filter(entry => entry.kind === kind).length
const counts = computed(() => isOpen.value
  ? {
      code: count('code'),
      password: count('password'),
      token: count('token'),
      trash: entries.value.length - live.value.length,
    }
  : null)

watch([entry, isOpen, entryId], ([entry]) => {
  if (entry?.kind)
    kind.value = entry.kind
  // Not here, or gone. While the vault is locked, nobody knows that.
  else if (isOpen.value)
    entryId.value = null
}, { immediate: true })

// One entry

const { shown, notes, codes, recoveryCodes, unreadable, outcome: copied, copy, show: reveal, mark, hide } = useEntries(vaults, locked, current, entries)
let takeSavedAway = () => {}
/** All open forms of this page, also those of an import */
const forms = openForms(vaults)
const { editing, drafts, look, add, edit, openDraft, discardDraft, discard, leave, toVault, onSaved } = useForm(forms, locked, { current, entries, use }, useTemplateRef<{ leave: () => Promise<boolean> }>('editor'), ({ id, vault, kind: saved, isLeaving }) => {
  takeSavedAway = toast(t('page.saved'))
  if (isLeaving || current.value?.number !== vault)
    return
  query.value = ''
  inTrash.value = false
  kind.value = saved
  entryId.value = id
})
/** Of the entry in the form, or else of the one that is shown */
const companions = useCompanions(entries, computed(() => editing.value
  ? editing.value.entry
  : entry.value))

// Over something else, "Saved" would speak of that.
watch(() => [
  editing.value,
  backupStep.value,
  keysStep.value,
  syncStep.value,
  isHome.value,
], (now, before) => {
  if (now.some((step, index) => step && step !== before[index]))
    takeSavedAway()
}, { flush: 'sync' })

async function copyEntry({ id, kind }: EntryView, what?: 'code') {
  const outcome = await copy(id, what)
  // For the row in the list
  copied.value = null
  if (outcome) {
    toast(outcomeText(outcome, what ?? kind!, Date.now()), outcome.type === 'copyFailed'
      ? {
          label: t('common.tryAgain'),
          run: () => void copyEntry({ id, kind } as EntryView, what),
        }
      : undefined)
  }
}

/** The text is on the screen already. */
async function copyRecoveryCode(text: string) {
  toast(t(await copyText(text)
    ? 'entry.copied'
    : 'entry.copyFailed', { kind: 'code' }))
}
async function markRecoveryCode(code: string, used: boolean) {
  try {
    await mark(entry.value!.id, code, used)
  }
  catch (error) {
    if (codeOf(error) !== 'GivenUp')
      toast(errorText(codeOf(error)))
  }
}

// The trash, earlier versions, and moving

const frame = useTemplateRef('frame')
const versions = useVersions(vaults, locked, current, entries)
const { entry: versionsFor, fields: versionFields, shown: shownVersion, saving: savingVersion, problem: versionProblem, unread: versionsUnread } = versions
const moving = useMove(vaults, locked, current, entries)
const { isOpen: asksWhere, entry: movedEntry, moving: isMoving, problem: moveProblem } = moving
const trash = useTrash(vaults, current, async (vault, entry) => {
  // Undo leads nobody away from something else.
  if (current.value?.number !== vault || !entry.kind || editing.value || inSettings.value || inTrash.value || isHome.value || versionsFor.value)
    return
  query.value = ''
  kind.value = entry.kind
  entryId.value = entry.id
  await nextTick()
  frame.value?.focusMain()
})
const erasing = useErasing(vaults, current, entries, () => void look())
const { due, reminder, erasing: isErasing, problem: eraseProblem } = erasing
const trashed = computed(() => entries.value.filter(({ inTrashSince }) => inTrashSince !== null).sort((a, b) => b.inTrashSince! - a.inTrashSince!))
function askToErase() {
  erasing.ask()
  void look()
}
function restore(id: string) {
  const entry = trashed.value.find(entry => entry.id === id)
  if (entry)
    void trash.restore(entry)
}
watch(editing, now => now && versions.close())

/** From the form. What was typed is saved or discarded first. */
async function act(what: 'versions' | 'move' | 'trash') {
  const id = editing.value?.form.entry
  if (!await leave())
    return
  const found = live.value.find(entry => entry.id === id)
  if (!found) {
    if (isOpen.value)
      toast(entryGone())
    return
  }
  inTrash.value = false
  entryId.value = found.id
  if (what === 'versions')
    versions.open(found.id)
  else if (what === 'move')
    moving.ask(found)
  else
    await trash.put(found)
}

/** Out of everything that stands beside the left column. The user was asked about a form before. */
function leavePlace() {
  inSettings.value = false
  inTrash.value = false
  versions.close()
  backup.leaveHome()
}

async function goTo(what: EntryType | 'trash' | 'settings') {
  if (!await leave())
    return
  importInto.value = null
  leavePlace()
  entryId.value = null
  query.value = ''
  if (what === 'settings')
    inSettings.value = true
  else if (what === 'trash')
    inTrash.value = true
  else
    kind.value = what
}
function showVault(number: number) {
  leavePlace()
  isRecovering.value = false
  entryId.value = null
  query.value = ''
  use(number)
}
async function goToVault(number: number) {
  if (await leave())
    showVault(number)
}

// Keys, and vaults as a whole

const keys = useKeys(vaults, locked, keysStep, backup, showVault, () => syncStep.value !== null)
const sync = useSync(vaults, syncStep, {
  show: showVault,
  setPassword: keys.startPassword,
  makeKit: keys.startKit,
})
async function toSync() {
  if (!await leave())
    return
  leavePlace()
  section.value = 'sync'
  inSettings.value = true
}
/** The vault with new keys to which this one belongs, or is it itself */
const freshVault = computed(() => own.value.find(({ number }) => {
  const fresh = vaults.fresh(number).value
  return !!fresh && [number, fresh.from].includes(current.value?.number ?? -1)
}))
async function toFresh() {
  if (await leave())
    keys.startFresh(freshVault.value!.number)
}
const newAccess = computed(() => current.value?.newAccess ?? null)
async function askAccess() {
  if (await leave())
    sync.askAccess(current.value!.number)
}
const removed = computed(() => vaults.views.value.filter(({ removed }) => removed).length)

// On a narrow page, one thing has the screen.

const isNarrow = useNarrow()
/** What is in front of the list: see `VaultFrame` */
const front = computed(() => {
  if (inSettings.value)
    return 'page'
  if (!isOpen.value)
    return null
  if (editing.value)
    return 'own'
  if (isHome.value || inTrash.value)
    return 'page'
  if (versionsFor.value)
    return 'own'
  return entry.value && 'page'
})
function toList() {
  if (inSettings.value || isHome.value || inTrash.value)
    leavePlace()
  else
    entryId.value = null
}
/** Until an open form is gone, the list keeps its place behind it. */
const hasList = computed(() => isOpen.value && !isHome.value && !inSettings.value && !inTrash.value && (isNarrow.value || (!versionsFor.value && !editing.value)))
function openEntry(id: string) {
  if (isNarrow.value)
    hide()
  entryId.value = id
}

// The address. One that somebody else wrote shows a place, and that is all: it is not even remembered as the last one.

const address = computed(() => current.value && writePlace({ vault: current.value.number, entry: entryId.value }))
async function followAddress() {
  const place = readPlace(location.hash)
  // A new kit is shown only once: no address takes it away.
  if (place && !keysStep.value && !syncStep.value && own.value.some(({ number }) => number === place.vault) && await leave() && show(place.vault)) {
    if (isRecovering.value)
      cancelRecovery()
    inSettings.value = false
    inTrash.value = false
    versions.close()
    query.value = ''
    entryId.value = place.entry
    // An entry that is gone leaves the address as it was before.
    await nextTick()
  }
}

// Unlocking

watch([
  isOpen,
  () => current.value?.number,
], ([isOpen, number], [, before]) => {
  if (!isOpen || number !== before) {
    query.value = ''
    needsPassword.value = null
  }
  // Another page was faster.
  else if (!unlocking.working) {
    isRecovering.value = false
  }
})

async function unlock(trying: Promise<Unlocked>) {
  const { number } = current.value!
  tries.value++
  try {
    const unlocked = await trying
    if (!unlocked || current.value?.number !== number || !isOpen.value)
      return
    isRecovering.value = false
    void sync.renewLogin(number)
    if (unlocked === 'newPassword')
      needsPassword.value = number
    use(number)
  }
  finally {
    tries.value--
  }
}
function cancelRecovery() {
  needsPassword.value = null
  giveUp()
  isRecovering.value = false
}
function takeKit(kit: Uint8Array) {
  isScanning.value = false
  void unlock(withScanned(kit))
}
// The vault opened, another one is shown, or something was locked.
watch(() => isRecovering.value && `${current.value?.number} ${unlocking.lastLock}`, () => isScanning.value = false)

// Import, and pictures that a popup hands over. These come from the start on, and wait for a locked vault.

const Import = defineAsyncComponent(() => import('./import/Import.vue'))
const handedOver = usePictures(vaults, receivePictures)
/** The same, as soon as the page is in the vault for it */
const picture = shallowRef<typeof handedOver.value>(null)
const isImporting = ref(false)
const importFrom = ref<'sources' | 'camera'>('sources')
const importsHere = computed(() => isOpen.value && !current.value!.readOnly && (isImporting.value || picture.value !== null))
watch([handedOver, vaults.isReady], ([state, isReady]) => {
  if (!isReady)
    return
  // The popup showed this vault, but nothing that was begun here may be lost for it.
  const isFree = !isImporting.value && !isRecovering.value && needsPassword.value === null && !backupStep.value && !keysStep.value && !syncStep.value && !taking.value && !editing.value
  if (state?.state === 'here' && state.vault !== null && state.vault !== current.value?.number && isFree && show(state.vault)) {
    entryId.value = null
    query.value = ''
  }
  picture.value = state
}, { immediate: true, flush: 'sync' })
watch(importsHere, (is) => {
  // The picture can be gone, and the import goes on. When the vault locks, it is over.
  isImporting.value = is
  if (is)
    takeSavedAway()
  else
    importFrom.value = 'sources'
}, { flush: 'sync' })
/** A locked vault opens first. */
function startImport(from: 'sources' | 'camera' = 'sources') {
  inSettings.value = false
  importFrom.value = from
  if (isOpen.value)
    isImporting.value = !current.value!.readOnly
  else
    importInto.value = current.value!.number
}
// Not for the first vault: the popup can have led here for it.
watch(() => current.value?.number, (_, before) => before !== undefined && (importInto.value = null))
watch(() => importInto.value !== null && isOpen.value && !tries.value && needsPassword.value === null && !backupStep.value && !keysStep.value && !syncStep.value, (isReady) => {
  if (!isReady)
    return
  importInto.value = null
  if (current.value!.readOnly) {
    toast(t('page.importReadOnly', {
      vault: vaultName(current.value!),
    }))
  }
  else {
    isImporting.value = true
  }
})
function closeImport() {
  isImporting.value = false
}
/** The vault that has new codes. Once they are in a backup, the files that they came from may go. */
const importedInto = ref<number | null>(null)
const importedPasswords = ref(false)
const cleansUp = computed(() => importedInto.value !== null && importedInto.value === current.value?.number && current.value.backup.state === 'fine')
function exportImported() {
  closeImport()
  void backUp()
}
function showImported(added: EntryType) {
  leavePlace()
  entryId.value = null
  query.value = ''
  kind.value = added
}
function showSaved({ vault, id }: SavedCode) {
  closeImport()
  leavePlace()
  kind.value = 'code'
  use(vault)
  entryId.value = id
}

/** Something is in front of the list or the lock screen. */
const isAway = computed(() => isNarrow.value && (!!front.value || !!locked.question.value || !!backupStep.value || !!keysStep.value || !!syncStep.value || importsHere.value || isRecovering.value || needsPassword.value !== null))
useBack(isAway, address, followAddress)

async function lockVault() {
  if (await leave())
    await lock()
}

/** The one place for the kit and the export, also for the steps that follow the first vault. */
async function backUp() {
  if (!await leave())
    return
  leavePlace()
  backup.showHome()
}
async function exportNow() {
  if (await leave())
    backup.startExport(current.value!.number)
}
function exportNew(number: number) {
  needsPassword.value = null
  backup.startExport(number)
}
/** Of a vault that does not open as usual. Only one that is missing can be replaced as a whole. */
function restoreStopped() {
  backup.open(problems.ofVault.value?.state === 'missing'
    ? current.value!.number
    : undefined)
}
/** Beside the list, not in front of something else. */
const offersDrafts = computed(() => isOpen.value && !editing.value && !inSettings.value && !isHome.value && drafts.value.length > 0)
// A page in front of the frame takes the focus with it, and earlier versions would keep the key of their entry behind it.
watch(() => !!keysStep.value || !!syncStep.value || !!backupStep.value || importsHere.value || needsPassword.value !== null, (isInFront) => {
  if (isInFront)
    versions.close()
  else if (document.activeElement === document.body)
    frame.value?.focusMain()
}, { flush: 'post' })
/** The trash says it itself. */
const remindsOfTrash = computed(() => reminder.value > 0 && !inTrash.value)

// The web app

if (web)
  keepNewVaults(vaults, web.persist)
/** The pages about sync and backups say it themselves. */
const missing = computed(() => web && isOpen.value && !isHome.value && !(inSettings.value && ['sync', 'backup'].includes(section.value))
  ? missingCopy(current.value!)
  : null)
const updating = ref<'working' | 'refused' | null>(null)
async function update() {
  updating.value = 'working'
  if (await web!.update() === 'refused')
    updating.value = 'refused'
}
async function setUpSync() {
  if (await leave())
    sync.startConnect(current.value!.number)
}
async function saveKit() {
  if (await leave())
    keys.startKit(current.value!.number)
}

function stopTaking() {
  cancelRecovery()
  taking.value = null
}

const isRenewing = renewWhenLocked(vaults, () => !unlocking.problem && !unlocking.wrong && !hasPicked.value && !isRecovering.value && !tries.value && needsPassword.value === null
  && !keysStep.value && !syncStep.value && !backupStep.value && !backup.problem.value && !waiting.value && !taking.value
  && !inSettings.value && importInto.value === null && !['waiting', 'here'].includes(handedOver.value?.state ?? '') && !updating.value
  && !ofDevice.value && !problems.isReplacing.value)
</script>

<template>
  <PageParts>
    <main v-if="isRenewing" />
    <Stopped v-else-if="ofDevice" :problems="problems" :vault="current" />
    <BackupPages v-else-if="backupStep && !tries && needsPassword === null" :backup="backup" :vaults="vaults" :keys="keys" :locked="locked" />
    <KeysPages v-else-if="keysStep" :keys="keys" :sync="sync" @entry="openEntry" />
    <SyncPages v-else-if="syncStep" :sync="sync" :vaults="vaults" />
    <FirstRun v-else-if="hasNone" :removed="removed" :installation="web?.installation.value" @create="keys.startCreating('first')" @restore="backup.open()" @join="sync.startJoin" @show-removed="keys.showRemoved" @install="web?.install()" @home="web?.openHome()">
      <component :is="everywhere" v-if="everywhere" :vaults="vaults" />
    </FirstRun>
    <main v-else-if="!current || (isRecovering && isOpen && unlocking.working)">
      <p v-if="isSlow" role="status" class="p-5 text-muted-foreground">
        {{ t('common.opening') }}
      </p>
    </main>
    <ScanKit v-else-if="isScanning && isRecovering && !isOpen" :context="t('page.recoveryContext', { vault: vaultName(current) })" @kit="takeKit" @back="isScanning = false" />
    <RecoverVault
      v-else-if="isRecovering && (!isStopped || taking) && !isOpen"
      :key="`${current.number}-${unlocking.lastLock}`"
      v-model:lock-after="unlocking.lockAfter"
      :vault="vaultName(current)"
      :strict="unlocking.strict"
      :working="unlocking.working"
      :wait="unlocking.wait"
      :problem="unlocking.problem"
      @open="(code, password) => unlock(withKit(code, password))"
      @scan="isScanning = true"
      @another-kit="giveUp"
      @cancel="cancelRecovery"
    />
    <ResetPassword v-else-if="isOpen && needsPassword === current.number" :vaults="vaults" :vault="current" :problems="problems" @done="needsPassword = null" @export="exportNew(current.number)" @cancel="cancelRecovery" />
    <Import
      v-else-if="importsHere"
      :key="current.number"
      :vaults="vaults"
      :forms="forms"
      :vault="current"
      :picture="picture"
      :starts="picture === null ? importFrom : null"
      @picture-done="handedOver = null"
      @saved="showSaved"
      @open="showImported"
      @close="closeImport"
      @added="passwords => { importedInto = current!.number; importedPasswords = passwords }"
      @export="exportImported"
    />
    <VaultFrame v-else ref="frame" :vaults="own" :listed="allVaults" :current="current.number" :shows="inSettings ? 'settings' : isHome ? null : inTrash ? 'trash' : kind" :counts="counts" :says-backup="missing !== null" :front="front" @vault="goToVault" @show="goTo" @lock="lockVault" @backup="backUp" @sync="toSync" @back="toList">
      <template v-if="waiting || (taking && !isOpen) || importInto !== null || offersDrafts || remindsOfTrash || cleansUp || newAccess || freshVault || missing || web?.waiting.value" #notice>
        <UpdateReady v-if="web?.waiting.value" :working="updating === 'working'" :refused="updating === 'refused'" @update="update" />
        <Notice v-if="newAccess" warning class="mx-3.5 my-2.5" :title="newAccess === 'password' ? t('page.newPassword') : t('page.newKit')">
          {{ t('page.newAccessAbout') }}
          <template #actions>
            <Button @click="askAccess">
              {{ t('common.continue') }}
            </Button>
          </template>
        </Notice>
        <Notice v-if="freshVault" warning class="mx-3.5 my-2.5" :title="t('fresh.notice', { vault: vaultName(freshVault) })">
          {{ t('fresh.noticeAbout') }}
          <template #actions>
            <Button @click="toFresh">
              {{ t('common.continue') }}
            </Button>
          </template>
        </Notice>
        <Notice v-if="cleansUp" class="mx-3.5 my-2.5" :title="importedPasswords ? t('backup.saved') : t('page.inBackup')">
          {{ importedPasswords ? sentences(t('import.checkPasswords'), t('import.cleanUpPasswordsLater')) : t('page.inBackupAbout') }}
          <template #actions>
            <Button kind="quiet" @click="importedInto = null">
              {{ t('common.gotIt') }}
            </Button>
          </template>
        </Notice>
        <TrashDue v-if="remindsOfTrash" :number="reminder" @review="goTo('trash')" @later="erasing.remindLater" />
        <DraftFound v-if="offersDrafts" :drafts="drafts" @open="openDraft" @discard="discardDraft" />
        <CanDelete v-if="web && missing" class="mx-3.5 my-2.5" :missing="missing" :installation="web.installation.value" :can-sync="!current.sync && !current.readOnly" @sync="setUpSync" @export="exportNow" @kit="saveKit" />
        <div v-if="waiting || (taking && !isOpen) || importInto !== null" class="px-3.5 py-2.5">
          <Notice v-if="taking" :title="t('page.taking')">
            {{ t('page.takingAbout') }}
            <template #actions>
              <Button kind="quiet" :disabled="unlocking.working" @click="stopTaking">
                {{ t('common.goBack') }}
              </Button>
            </template>
          </Notice>
          <Notice v-else-if="waiting" :title="t('page.openFirst', { vault: vaultName(own.find(({ number }) => number === waiting!.number) ?? { number: waiting.number, name: null }) })">
            {{ waiting.source === undefined ? t('page.thenBackup') : t('page.thenCompare') }}
            <template #actions>
              <Button kind="quiet" @click="waiting = null">
                {{ t('common.cancel') }}
              </Button>
            </template>
          </Notice>
          <Notice v-else :title="t('page.openFirst', { vault: vaultName(current) })">
            {{ importFrom === 'camera' ? t('page.thenScan') : t('page.thenImport') }}
            <template #actions>
              <Button kind="quiet" @click="importInto = null">
                {{ t('common.cancel') }}
              </Button>
            </template>
          </Notice>
        </div>
      </template>
      <template v-if="hasList" #list="{ notices }">
        <EntryList
          :key="current.number"
          v-model:query="query"
          :entries="entries"
          :kind="kind"
          :shown="isNarrow ? { ...allCodes, ...shown } : allCodes"
          :outcome="isNarrow ? copied : null"
          :opened="isNarrow ? undefined : entryId"
          :has-pages="isNarrow"
          @open="openEntry"
          @copy="id => copy(id)"
          @show="id => reveal(id)"
          @hide="id => hide('secret', id)"
        >
          <template v-if="!current.readOnly" #beside>
            <Button v-if="!isNarrow" kind="quiet" @click="isImporting = true">
              {{ t('page.import') }}
            </Button>
            <AddEntry :kind="kind" :scans="isNarrow" @scan="startImport('camera')" @add="add(kind)" />
          </template>
          <template #top>
            <!-- What was searched for stands above the keyboard of a phone. -->
            <component :is="notices" v-if="notices && !query" />
            <Problems :problems="listed" @act="problem => problem.type === 'mayBeRemoved' ? backUp() : problem.type === 'sameName' ? toSync() : problems.act(problem)" @dismiss="problems.dismiss" />
          </template>
          <template #empty>
            <EmptyVault in-page :kind="kind" :vault="current" @add="add(kind)" @import="isImporting = true" />
          </template>
        </EntryList>
      </template>

      <SettingsPage v-if="inSettings" v-model:section="section" :vaults="vaults" :vault="current" :backup="backup" :keys="keys" :sync="sync" :filling="filling" :web="web" @unlock="inSettings = false, importInto = null" @import="startImport()" />
      <Stopped
        v-else-if="isStopped && !taking"
        inside
        :problems="problems"
        :vault="current"
        :working="backup.working.value"
        :failure="backup.problem.value"
        @take="backup.take"
        @restore="restoreStopped"
        @earlier="backup.openEarlier(current.number)"
        @forget="backup.forget(current.number)"
      />
      <LockScreen
        v-else-if="!isOpen"
        :key="unlocking.lastLock"
        v-model:lock-after="unlocking.lockAfter"
        :vaults="own"
        :current="current.number"
        :unlocking="unlocking.working"
        :wrong="unlocking.wrong"
        :wait="unlocking.wait"
        :problem="unlocking.problem"
        :passkey="taking ? null : unlocking.passkey"
        @unlock="password => unlock(withPassword(password))"
        @passkey="unlock(withPasskey())"
        @switch="goToVault"
        @recover="giveUp(), isRecovering = true"
      />
      <EntryEditor v-else-if="editing" ref="editor" :key="editing.key" :locked="locked" :own="own" :editing="editing" :companions="companions" :saved="onSaved" @vault="toVault" @close="discard" @act="act" />
      <BackupHome v-else-if="isHome" :backup="backup" :keys="keys" :vaults="vaults" :vault="current" />
      <Trash
        v-else-if="inTrash"
        :key="current.number"
        :entries="trashed"
        :due="due"
        :drafts="drafts"
        :read-only="current.readOnly"
        :erasing="isErasing"
        :problem="eraseProblem"
        @restore="restore"
        @review="askToErase"
        @erase="erasing.erase"
      />
      <EarlierVersions
        v-else-if="versionsFor"
        :key="`versions ${versionsFor.id}`"
        :entry="versionsFor"
        :fields="versionFields ?? []"
        :loading="!versionFields && !versionsUnread"
        :shown="shownVersion"
        :read-only="current.readOnly || !versionsFor.canEdit"
        :saving="savingVersion"
        :problem="versionProblem"
        :unread="versionsUnread"
        @show="versions.show"
        @hide="versions.hide"
        @copy="versions.copy"
        @choose="versions.choose"
        @clear="versions.clear"
        @retry="versions.read"
        @close="versions.close"
      />
      <EntryDetail
        v-else-if="entry"
        :key="entry.id"
        :entry="entry"
        :companions="companions"
        :read-only="current.readOnly"
        :shown="shown[entry.id]"
        :notes="notes[entry.id]"
        :code="codes[entry.id]"
        :recovery-codes="recoveryCodes[entry.id]"
        :unreadable="unreadable[entry.id]"
        :movable="own.length > 1"
        @copy="what => copyEntry(entry!, what)"
        @show="what => reveal(entry!.id, what)"
        @hide="what => hide(what)"
        @copy-recovery-code="copyRecoveryCode"
        @mark-recovery-code="markRecoveryCode"
        @open="({ id }) => openEntry(id)"
        @edit="edit(entry.id)"
        @versions="versions.open(entry.id)"
        @move="moving.ask(entry)"
        @lock="locked.lock(current.number, entry.id)"
        @lock-rest="locked.lockRest(current.number, entry.id)"
        @remove-lock="locked.unlock(current.number, entry.id)"
        @trash="trash.put(entry)"
      />
      <p v-else-if="counts?.[kind]" class="p-5 text-muted-foreground">
        {{ t('page.choose') }}
      </p>
    </VaultFrame>
    <MoveEntry v-if="movedEntry && current" v-model:open="asksWhere" :entry="movedEntry" :vaults="own" :from="current.number" :moving="isMoving" :problem="moveProblem" @move="moving.move" />
    <Locked :locked="locked" @versions="versions.open" />
    <Dialog v-if="platform.signIn.cancel" open :title="t('sync.signIn')" @update:open="platform.signIn.cancel?.()">
      <Button @click="platform.signIn.cancel?.()">
        {{ t('common.cancel') }}
      </Button>
    </Dialog>
  </PageParts>
</template>
