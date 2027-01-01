<script setup lang="ts">
import type { SavedCode } from '@local/app/useNewCode'
import type { Unlocked } from '@local/app/useUnlock'
import type { Vaults } from '@local/app/vault/client'
import type { CopyHow, PopupProblem } from '@local/ui'
import type { EntryType } from '@y3p/core'
import { openForms, POPUP_DELAY } from '@local/app/drafts'
import Locked from '@local/app/Locked.vue'
import { useCompanions } from '@local/app/site-passkeys/useCompanions'
import { useAllCodes } from '@local/app/useAllCodes'
import { useEntries } from '@local/app/useEntries'
import { useForm } from '@local/app/useForm'
import { useLocked } from '@local/app/useLocked'
import { useProblems } from '@local/app/useProblems'
import { useTrash } from '@local/app/useTrash'
import { useUnlock } from '@local/app/useUnlock'
import { useVaults } from '@local/app/useVaults'
import { entryGone } from '@local/app/vault/texts'
import { t } from '@local/locales'
import { AddEntry, Button, ChooseToFill, EmptyVault, EntryList, isSealed, LockScreen, NoVault, OtherVault, PageParts, PasskeyHere, PasskeySignal, PopupBox, PopupFrame, Problems, RememberSite, SaveLogin, toast, vaultName, VaultSwitcher } from '@local/ui'
import { computed, defineAsyncComponent, ref, useTemplateRef, watch } from 'vue'
import { goToFullPage, openFullPage } from '../open'
import { useHere } from '../site-passkeys/useHere'
import { useSignals } from '../site-passkeys/useSignals'
import { useFill } from '../useFill'
import { useLogin } from '../useLogin'

const { vaults } = defineProps<{ vaults: Vaults }>()

// Most popups close without them.
const EntryEditor = defineAsyncComponent(() => import('@local/app/EntryEditor.vue'))
const DraftFound = defineAsyncComponent(() => import('@local/app/Drafts.vue'))
const Stopped = defineAsyncComponent(() => import('@local/app/Stopped.vue'))
const SiteRequest = defineAsyncComponent(() => import('@local/app/site-passkeys/SiteRequest.vue'))

const { own, listed: allVaults, current, entries, hasNone, isSlow, use, lock } = useVaults(vaults)
const problems = useProblems(vaults, current)
/** Asks for what opens the extra lock of an entry. */
const locked = useLocked(vaults)
const { ofDevice, isStopped, listed } = problems
const { state: unlocking, withPassword, withPasskey } = useUnlock(vaults, current, problems.isOnlyHere)
const kind = ref<EntryType>('code')
const allCodes = useAllCodes(vaults, current, entries)
const { website, quickPassword, matching, firstKind, other, problem, filling, outcome: filled, asked, ...filler } = useFill(vaults, locked, current)
/** Passkeys for the page */
const { website: passkeyWebsite, state: passkeyState, key: passkeyKey, matching: passkeysHere, answering, ...here } = useHere(vaults)
const { notice, dismiss: dismissSignal } = useSignals(here.origin, entries)
const fitting = computed(() => [
  ...matching.value,
  ...passkeysHere.value.get(current.value?.number ?? 0)?.filter(id => !matching.value.includes(id)) ?? [],
])
/** The user goes to another kind, or an entry was saved: from then on, it stays. */
let isKindChosen = false
watch(firstKind, (first) => {
  if (first && !isKindChosen)
    kind.value = first
}, { immediate: true })
function choose(chosen: EntryType) {
  isKindChosen = true
  kind.value = chosen
}
const { shown, unreadable, outcome, copy, show, hide } = useEntries(vaults, locked, current, entries)
const forms = openForms(vaults, POPUP_DELAY)
const { editing, drafts, add, edit, openDraft, discardDraft, discard, leave, toVault, onSaved } = useForm(forms, locked, { current, entries, use }, useTemplateRef<{ leave: () => Promise<boolean> }>('editor'), ({ id, vault, kind }) => showSaved({ id, vault }, kind))

const generateFor = ref<string>()
async function generatePassword() {
  if (!website.value || editing.value)
    return
  generateFor.value = website.value
  await add('password')
  if (!editing.value)
    generateFor.value = undefined
}
watch(editing, (now, before) => {
  if (now && !before)
    return
  generateFor.value = undefined
}, { flush: 'sync' })

/** A login that was typed on the page */
const login = useLogin(vaults, current, {
  async add(changes) {
    await add('password', changes)
    if (editing.value)
      login.forget()
  },
  async edit(number, id, changes) {
    use(number)
    await edit(id, changes)
    if (editing.value)
      login.forget()
  },
})
const { found: typedLogin, state: loginState, isTyped: hasTyped, entries: loginEntries } = login
async function readLogin() {
  if (!await login.read())
    toast(t('popup.loginUnread'))
}

const companions = useCompanions(entries, computed(() => editing.value?.entry))

/** Of an entry of the current vault. The list has a place for one outcome only: the last. */
function sayNothing() {
  outcome.value = null
  filled.value = null
}
// What was copied before is no news any more.
watch(filled, said => said && (outcome.value = null))
function fill(id: string) {
  sayNothing()
  return filler.fill(id)
}
async function copyEntry(id: string, how?: CopyHow) {
  const picked = how === 'again'
    ? null
    : filler.pick(id, how === 'withCtrl')
  if (picked === 'waits')
    return
  sayNothing()
  // One with the extra lock is copied only for whoever wants that: here, it would ask first.
  if (picked === 'done' || (picked === 'asks' && isSealed(entries.value.find(entry => entry.id === id)!)))
    return
  const said = await copy(id)
  if (!picked && said?.type === 'copied')
    await filler.copied(id)
}

/** A row with nothing to copy: only a passkey */
function openEntry(id: string) {
  return leaveFor(openFullPage(`${current.value!.number}/${id}`))
}

/** Secrets that did not open the last time, although the key was right */
const damaged = computed((): PopupProblem[] => Object.entries(unreadable.value).flatMap(([id, fields]) => fields.map(field => ({
  type: 'unreadable',
  field,
  name: entries.value.find(entry => entry.id === id)?.name ?? '',
}))))

function dismiss(given: PopupProblem) {
  if (given.type === 'unreadable')
    unreadable.value = {}
  else
    problems.dismiss(given)
}

// A code on the page behind the popup

const Scan = defineAsyncComponent({
  loader: () => import('./Scan.vue'),
  loadingComponent: PopupBox,
  delay: 0,
})
/** The vault for the code, as long as the page is being scanned */
const scansFor = ref<number | null>(null)
function scan() {
  sayNothing()
  scansFor.value = current.value!.number
}
function showSaved({ vault, id }: SavedCode, savedKind: EntryType = 'code') {
  scansFor.value = null
  choose(savedKind)
  use(vault)
  if (!id)
    return toast(t('popup.saved'))
  outcome.value = {
    id,
    type: 'saved',
    vault: vaultName(own.value.find(({ number }) => number === vault)!),
  }
}

// The question stands below the list that it is about.
watch([kind, editing, scansFor, answering], filler.refuse)

async function unlock(trying: Promise<Unlocked>) {
  const { number } = current.value!
  if (await trying)
    use(number)
}

/** Chrome leaves the popup open if the page is in another window. */
async function leaveFor(page: Promise<void>) {
  await page
  close()
}

function toBackup() {
  return leaveFor(openFullPage(`backup=${current.value!.number}`))
}

function toSync() {
  return leaveFor(openFullPage(`sync=${current.value!.number}`))
}

/** Chrome asks for the camera in a window that closes the popup. */
function toCamera(number: number) {
  return leaveFor(openFullPage(`camera=${number}`))
}

const trash = useTrash(vaults, current)
/** From the form of a draft. Earlier versions and moving are on the full page. */
async function act(what: 'versions' | 'move' | 'trash') {
  const id = editing.value?.form.entry
  if (!await leave())
    return
  const found = entries.value.find(entry => entry.id === id && entry.inTrashSince === null)
  if (!found) {
    if (current.value?.open)
      toast(entryGone())
    return
  }
  if (what === 'trash')
    return await trash.put(found)
  await leaveFor(openFullPage(`${current.value!.number}/${found.id}`))
}

/** What replaces a vault, or needs a file, is on the full page. */
function settle() {
  return leaveFor(openFullPage(current.value
    ? String(current.value.number)
    : ''))
}
</script>

<!-- Nothing is drawn before it is known what: usually, that is the list. -->
<template>
  <PageParts popup>
    <PopupBox v-if="ofDevice">
      <Stopped inside :problems="problems" :vault="current" @take="settle" @restore="settle" @earlier="settle" @forget="settle" />
    </PopupBox>
    <PopupBox v-else-if="hasNone">
      <NoVault @open-page="leaveFor(goToFullPage())" />
    </PopupBox>
    <PopupBox v-else-if="!current">
      <p v-if="isSlow" role="status" class="p-5 text-muted-foreground">
        {{ t('common.opening') }}
      </p>
    </PopupBox>
    <PopupBox v-else-if="isStopped">
      <header v-if="own.length > 1" class="px-edge pt-2 font-650">
        <VaultSwitcher :vaults="own" :current="current.number" @switch="use" />
      </header>
      <Stopped inside :problems="problems" :vault="current" @take="settle" @restore="settle" @earlier="settle" @forget="settle" />
    </PopupBox>
    <div v-else-if="answering" class="h-[560px] w-[420px] overflow-y-auto">
      <SiteRequest :key="answering.id" :vaults="vaults" :locked="locked" :waiting="answering" :channel="here.channel" signs-at-once @recover="number => leaveFor(openFullPage(`recover=${number}`))" />
    </div>
    <Scan v-else-if="scansFor !== null" :key="scansFor" :vaults="vaults" :forms="forms" :number="scansFor" @saved="showSaved" @camera="toCamera(scansFor)" @close="scansFor = null" />
    <PopupBox v-else-if="!current.open">
      <PasskeyHere v-if="passkeyState === 'missed' && passkeyWebsite" :website="passkeyWebsite" state="missed" />
      <SaveLogin v-if="typedLogin && loginState === 'unlock'" :website="typedLogin.origin" :account="typedLogin.login.account" state="unlock" />
      <LockScreen
        :key="unlocking.lastLock"
        v-model:lock-after="unlocking.lockAfter"
        :vaults="own"
        :current="current.number"
        :unlocking="unlocking.working"
        :wrong="unlocking.wrong"
        :wait="unlocking.wait"
        :problem="unlocking.problem"
        :passkey="unlocking.passkey"
        @unlock="password => unlock(withPassword(password))"
        @passkey="unlock(withPasskey())"
        @switch="use"
        @recover="leaveFor(openFullPage(`recover=${current.number}`))"
      />
    </PopupBox>
    <PopupBox v-else-if="editing">
      <EntryEditor ref="editor" :key="editing.key" :generate-for="generateFor" :locked="locked" :own="own" :editing="editing" :companions="companions" in-popup :saved="onSaved" @vault="toVault" @close="discard" @act="act" @camera="toCamera" />
    </PopupBox>
    <PopupFrame
      v-else
      :key="current.number"
      :kind="kind"
      :vaults="own"
      :listed="allVaults"
      :current="current.number"
      @update:kind="choose"
      @switch="use"
      @scan="scan"
      @open-page="leaveFor(openFullPage(String(current.number)))"
      @backup="toBackup"
      @sync="toSync"
      @lock="lock"
    >
      <EntryList
        :entries="entries"
        :kind="kind"
        :website="website"
        :matching="fitting"
        :shown="{ ...allCodes, ...shown }"
        :outcome="filled ?? outcome"
        :filling="filling"
        :picks="filler.picksKind(kind)"
        @copy="copyEntry"
        @show="show"
        @hide="id => hide('secret', id)"
        @fill="fill"
        @open="openEntry"
      >
        <template v-if="!current.readOnly" #beside>
          <AddEntry :kind="kind" @add="add(kind)" />
        </template>
        <template #top>
          <PasskeySignal
            v-if="notice && passkeyState !== 'signIn'"
            :key="notice.signal.id"
            :entries="notice.affected"
            :website="passkeyWebsite ?? notice.signal.origin"
            :details="notice.signal.kind === 'details' ? notice.signal : undefined"
            @review="openEntry"
            @dismiss="dismissSignal(notice.signal.id)"
          />
          <PasskeyHere v-if="passkeyState && passkeyWebsite" :key="passkeyKey" :website="passkeyWebsite" :state="passkeyState" @sign-in="here.signIn" @reload="here.reload" />
          <SaveLogin
            v-if="typedLogin && (loginState === 'known' || loginState === 'choose')"
            :website="typedLogin.origin"
            :account="typedLogin.login.account"
            :state="loginState"
            :entries="loginEntries"
            :read-only="!!current.readOnly"
            @update="login.update"
            @add="login.save"
            @dismiss="login.forget"
          />
          <Button v-else-if="hasTyped" kind="quiet" @click="readLogin">
            {{ t('popup.loginHere') }}
          </Button>
          <Button v-if="quickPassword && kind === 'password' && website && !current.readOnly" kind="quiet" @click="generatePassword">
            {{ t('generator.title') }}
          </Button>
          <ChooseToFill v-if="filler.picksKind(kind)" :website="website!" :no-match="filler.hasNoMatch(kind)" />
          <DraftFound v-if="drafts.length" :drafts="drafts" @open="openDraft" @discard="discardDraft" />
          <OtherVault v-if="other && website" :vault="other" :website="website" @switch="use" />
          <Problems
            :problems="[...problem ? [problem] : [], ...damaged, ...listed]"
            @act="given => given.type === 'mayBeRemoved' ? toBackup() : given.type === 'sameName' ? toSync() : filler.act(given) || problems.act(given)"
            @dismiss="given => filler.act(given) || dismiss(given)"
          />
        </template>
        <template #empty>
          <EmptyVault :kind="kind" :vault="current" @scan="scan" @add="add(kind)" />
        </template>
      </EntryList>
      <template v-if="asked" #bottom>
        <RememberSite :key="`${asked.turn} ${asked.entry.websites.length}`" :entry="asked.entry" :website="asked.website" :fills="asked.fills" @allow="filler.allow" @once="filler.fillOnce" @refuse="filler.refuse" />
      </template>
    </PopupFrame>
    <Locked :locked="locked" />
  </PageParts>
</template>
