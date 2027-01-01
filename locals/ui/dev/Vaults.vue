<script setup lang="ts">
import type { CompareProblem, CopyKind, DeviceSettings, KeysChanged, LookChoice, PlainFormat, SecretPlace, Shown, VaultSettings } from '../src/index'
import { computed, ref, watchEffect } from 'vue'
import {
  AddPasskey,
  AdvancedSettings,
  applyTheme,
  AskPassword,
  BackupState,
  ChangeKit,
  ChangePassword,
  CompareCopies,
  CopyToNewVault,
  EarlierCopies,
  FillingSettings,
  FreshKeys,
  FreshList,
  LookSettings,
  ManageVaults,
  MovingSettings,
  OpenAsSeparate,
  PageParts,
  PlainExport,
  readTheme,
  RecoverVault,
  RemovedVaults,
  RemoveVault,
  SetPassword,
  Settings,
  StoreProblem,
  themeOf,
  toast,
  UnlockingSettings,
} from '../src/index'
import { counts, savedKit } from './setup-data'
import { chosen } from './theme'
import * as data from './vaults-data'

// Settings, and all that they lead to. `?screen=CompareCopies&state=earlier` opens one screen in one state.

const address = new URLSearchParams(location.search)
const state = address.get('state') ?? ''
const screen = ref(address.get('screen') || 'Settings')
const vault = 'Personal'
/** The last thing that the app would do */
const done = ref('')
const working = ref(false)

/** As long as the work of the core takes */
async function work(next: () => void) {
  working.value = true
  await new Promise(resolve => setTimeout(resolve, 200))
  working.value = false
  next()
}
function did(what: string, next = screen.value) {
  done.value = what
  screen.value = next
}

const failure = 'There is no space left on this device. Free some, then try again.'
const problem = ref<string | undefined>(state === 'failed'
  ? failure
  : undefined)

// Exporting without encryption
const plain = ref({
  format: (state === 'links' || state === 'csv'
    ? state
    : 'json') as PlainFormat,
  parts: [
    'parts',
    'links',
    'csv',
    'newer',
    'nothing',
    'locked',
    'damaged',
    'notSaved',
  ].includes(state)
    ? data.plainParts(state)
    : null,
  result: state === 'saved' || state === 'handed'
    ? { state, file: 'y3p-2026-12-26-0915-NOT-ENCRYPTED.json' } as const
    : null,
})

// Comparing
const kinds: Record<string, CopyKind> = {
  earlier: 'earlier',
  removed: 'removed',
  device: 'device',
  other: 'other',
}
const differences = ref({
  none: [],
  fromTrash: data.fromTrash,
  tooLarge: data.manyVersions,
  locked: data.lockedDifferences,
}[state] ?? data.differences)
const shown = ref<(SecretPlace & { value: Shown })[]>([])
const compareProblem = ref<CompareProblem | null>(null)
const isSame = (a: SecretPlace, b: SecretPlace) => a.id === b.id && a.key === b.key && a.side === b.side

function show(secret: SecretPlace) {
  const text = data.secrets[`${secret.id} ${secret.key} ${secret.side}`] ?? 'invented'
  shown.value = [
    ...shown.value,
    {
      ...secret,
      value: { text },
    },
  ]
}
function bringBack(picks: unknown) {
  compareProblem.value = null
  work(() => {
    if (state === 'tooLarge' || state === 'changed') {
      compareProblem.value = state
      if (state === 'changed')
        differences.value = data.differences.slice(1)
    }
    else {
      did(JSON.stringify(picks), 'Settings')
    }
  })
}

// Vaults
const vaults = ref(data.vaults)
const removed = ref(state === 'empty'
  ? []
  : data.removedVaults)
function rename(number: number, name: string) {
  problem.value = undefined
  work(() => {
    if (state === 'failed') {
      problem.value = failure
      return
    }
    vaults.value = vaults.value.map(vault => vault.number === number
      ? { ...vault, name }
      : vault)
    toast('Name saved')
  })
}
function leave(number: number, what: string) {
  work(() => {
    removed.value = removed.value.filter(vault => vault.number !== number)
    did(what)
  })
}

// Keys
const fresh = data.freshKeys(state)
const entries = ref(data.freshList(state))
function tick(id: string, isDone: boolean) {
  entries.value.find(entry => entry.id === id)!.isDone = isDone
  did(`tick ${id} ${isDone}`)
}
const changed = ref<KeysChanged | null>({
  done: { deleted: 0, oldCopyLeft: false },
  left: { deleted: 2, oldCopyLeft: true },
  stuck: { deleted: 0, oldCopyLeft: true },
  skipped: { deleted: 2, oldCopyLeft: true },
  strictDone: { deleted: 0, oldCopyLeft: false },
  strictSkipped: { deleted: 0, oldCopyLeft: false },
}[state] ?? null)
function changeAgain() {
  problem.value = undefined
  work(() => {
    if (state === 'stuck')
      problem.value = failure
    else
      changed.value = { deleted: 0, oldCopyLeft: false }
  })
}
const kit = {
  ...savedKit,
  kind: state.startsWith('strict')
    ? 'strict' as const
    : 'normal' as const,
}
const copied = ref({
  copied: data.copied(false, true),
  some: data.copied(false, false),
  damaged: {
    ...data.copied(false, false),
    refused: data.lockedDifferences.slice(2).map(({ there }) => there),
  },
  end: data.copied(true, true),
  someEnd: data.copied(true, false),
  newer: data.copied(false, true, {
    entries: [data.differences[0]!.there!],
    others: 2,
  }),
  notKnown: data.copied(false, true, null),
  unknown: {
    ...data.copied(false, false),
    refused: [],
    conflicts: [],
    hasUnknown: true,
  },
}[state] ?? null)
/** Codes that begin with S are those of strict kits. */
const isStrict = ref(state === 'strict')
function recover(code: string, password: string | null) {
  problem.value = undefined
  work(() => {
    if (state === 'wrong') {
      problem.value = 'This kit does not open it.'
    }
    else if (code.startsWith('S') && password === null) {
      isStrict.value = true
    }
    else {
      did(password === null
        ? 'opened'
        : `opened with ${password}`, 'SetPassword')
    }
  })
}
const isOldPassword = ref(false)
function copy(vault: { password: string, withTrash: boolean }) {
  isOldPassword.value = false
  work(() => {
    if (vault.password === 'the old password') {
      isOldPassword.value = true
      return
    }
    copied.value = data.copied(false, true)
    did(vault.withTrash ? 'with the trash' : 'without the trash')
  })
}

// Settings
const section = ref((address.get('section') ?? 'look') as 'look')
const look = ref<LookChoice>({ look: chosen.look, mode: chosen.mode, colours: null })
watchEffect(() => applyTheme(document.documentElement, themeOf(look.value), look.value.mode))
const device = ref<DeviceSettings>({
  showCodes: false,
  rememberWebsites: true,
  fillFromMenu: false,
  clearAfter: 30,
  buttonDelay: 500,
  hideAfter: 30,
  passwordReminder: 7,
})
const settings = ref<VaultSettings>({ lockAfter: 30, lockWithComputer: true, showName: false })
const isOpen = computed(() => state !== 'locked')
const read = ref<ReturnType<typeof readTheme>>()
/** The file is the text in the address. */
function openTheme() {
  read.value = undefined
  work(() => {
    read.value = readTheme(address.get('file') ?? '')
    if ('theme' in read.value)
      look.value = { ...look.value, look: read.value.theme.look, colours: read.value.theme }
  })
}
</script>

<template>
  <PageParts>
    <CompareCopies
      v-if="screen === 'CompareCopies'"
      :vault="vault"
      :copy="{ kind: kinds[state] ?? 'backup', at: data.backupAt, needsNewerVersion: state === 'newer', hasUnknown: state === 'newer' || state === 'unknown' }"
      :differences="differences"
      :shown="shown"
      :working="working"
      :problem="compareProblem"
      @show="show"
      @hide="place => shown = shown.filter(secret => !isSame(secret, place))"
      @save="bringBack"
      @separate="screen = 'OpenAsSeparate'"
      @cancel="did('cancel', 'Settings')"
    />
    <OpenAsSeparate
      v-else-if="screen === 'OpenAsSeparate'"
      :vault="vault"
      :alone="state === 'alone'"
      :saved-at="data.backupAt"
      :counts="counts"
      :trash="4"
      :is-old-password="isOldPassword"
      :working="working"
      :problem="problem"
      :result="copied"
      @create="copy"
      @kit="did('kit')"
      @done="screen = 'Settings'"
      @cancel="screen = 'CompareCopies'"
    />
    <EarlierCopies v-else-if="screen === 'EarlierCopies'" :vault="vault" :copies="state === 'empty' ? [] : data.earlierCopies" @compare="id => did(id, 'CompareCopies')" @back="screen = 'Settings'" />
    <StoreProblem
      v-else-if="screen === 'StoreProblem'"
      :vault="vault"
      :problem="data.storeProblems[state] ?? data.storeProblems.copyNewer!"
      :working="working"
      :failure="problem"
      @take="which => work(() => did(which))"
      @restore="did('restore')"
      @earlier="did('earlier')"
      @forget="did('forget')"
      @retry="work(() => did('retry'))"
      @read="did('read')"
      @replace="did('replace')"
    />
    <RecoverVault
      v-else-if="screen === 'RecoverVault'"
      v-model:lock-after="settings.lockAfter"
      :vault="vault"
      :strict="isStrict"
      :working="working"
      :wait="state === 'waits' ? 8 : 0"
      :problem="problem"
      @open="recover"
      @another-kit="isStrict = false"
      @scan="did('scan')"
      @cancel="did('cancel')"
    />
    <PlainExport
      v-else-if="screen === 'PlainExport'"
      :vault="vault"
      :parts="plain.parts"
      :format="plain.format"
      :working="working"
      :problem="state === 'wrong' ? 'This is not the master password of this vault. Wait 2 seconds, then try again.' : state === 'notSaved' ? failure : problem"
      :result="plain.result"
      @check="(_password, format) => work(() => plain = { format, parts: data.plainParts(''), result: null })"
      @save="work(() => plain = { ...plain, result: { state: 'saved', file: 'y3p-2026-12-26-0915-NOT-ENCRYPTED.json' } })"
      @backup="did('export', 'Settings')"
      @done="screen = 'Settings'"
    />
    <SetPassword
      v-else-if="screen === 'SetPassword'"
      :vault="vault"
      :working="working"
      :problem="problem"
      :result="changed"
      @change="work(() => changed = { deleted: 1, oldCopyLeft: false })"
      @export="did('export')"
      @again="changeAgain"
      @done="screen = 'Settings'"
      @later="did('later')"
    />
    <AskPassword
      v-else-if="screen === 'AskPassword'"
      :vault="vault"
      can-copy
      :working="working"
      :problem="state === 'wrong' ? 'This is not the master password of this vault. Wait 2 seconds, then try again.' : problem"
      @check="work(() => screen = 'ChangePassword')"
      @new-vault="screen = 'CopyToNewVault'"
      @cancel="screen = 'Settings'"
    />
    <AddPasskey v-else-if="screen === 'AddPasskey'" :vault="vault" :working="working" :problem="problem" @add="work(() => screen = 'Settings')" @cancel="screen = 'Settings'" />
    <ChangePassword
      v-else-if="screen === 'ChangePassword'"
      :vault="vault"
      :kit="kit"
      :working="working"
      :problem="problem"
      :result="changed"
      @change="work(() => changed = { deleted: 1, oldCopyLeft: false })"
      @new-vault="screen = 'CopyToNewVault'"
      @export="did('export')"
      @again="changeAgain"
      @done="screen = 'Settings'"
      @cancel="screen = 'Settings'"
    />
    <ChangeKit
      v-else-if="screen === 'ChangeKit'"
      :vault="vault"
      :kit="kit"
      :working="working"
      :problem="problem"
      :result="changed"
      :is-saved="!/skipped/i.test(state)"
      @make="kind => work(() => did(`made a ${kind} kit`))"
      @new-vault="screen = 'CopyToNewVault'"
      @export="did('export')"
      @again="changeAgain"
      @done="screen = 'Settings'"
      @cancel="screen = 'Settings'"
    />
    <CopyToNewVault
      v-else-if="screen === 'CopyToNewVault'"
      :vault="vault"
      :entries="16"
      :trash="state === 'noTrash' ? 0 : 4"
      :drafts="state === 'drafts' ? 2 : 0"
      :is-old-password="isOldPassword"
      :working="working"
      :problem="problem"
      :result="copied"
      @create="copy"
      @kit="screen = 'FreshKeys'"
      @done="screen = 'Settings'"
      @cancel="screen = 'Settings'"
    />
    <FreshKeys
      v-else-if="screen === 'FreshKeys'"
      v-bind="fresh"
      :changed="{ done: entries.filter(entry => entry.isDone).length, all: entries.length }"
      :working="working"
      :problem="problem"
      @kit="did('kit')"
      @export="did('export')"
      @connect="did('connect')"
      @add-device="did('addDevice')"
      @websites="did('websites', 'FreshList')"
      @lock-out="did('lockOut')"
      @end-old="did('endOld')"
      @unlock-old="did('unlockOld')"
      @remove="did('remove')"
      @hide="did('hide', 'Settings')"
      @close="did('close', 'Settings')"
    />
    <FreshList
      v-else-if="screen === 'FreshList'"
      :vault="fresh.vault"
      :entries="entries"
      :working="working"
      :problem="problem"
      @tick="tick"
      @open="id => did(`open ${id}`)"
      @visit="address => did(`visit ${address}`)"
      @back="did('back', 'FreshKeys')"
    />
    <RemoveVault
      v-else-if="screen === 'RemoveVault'"
      :vault="state === 'locked' ? 'Vault 02' : vault"
      :changed-at="data.backupAt"
      :last-backup="state === 'locked' ? null : { at: data.backupAt, kit: state === 'noKit' ? null : '7M2K', doubt: null }"
      :working="working"
      :problem="problem"
      @remove="work(() => did('removed', 'RemovedVaults'))"
      @cancel="screen = 'Settings'"
    />
    <RemovedVaults
      v-else-if="screen === 'RemovedVaults'"
      :vaults="removed"
      :working="working"
      :problem="problem"
      @put-back="number => leave(number, `put back ${number}`)"
      @compare="did('compare', 'CompareCopies')"
      @delete-for-good="number => leave(number, `deleted ${number}`)"
      @back="screen = 'Settings'"
    />
    <main v-else class="flex flex-col md:h-dvh">
      <h1 class="sr-only">
        Settings
      </h1>
      <Settings v-model:section="section" :fills="state !== 'web'" :vault="state === 'noVault' ? null : vault">
        <LookSettings
          v-if="section === 'look'"
          v-model:choice="look"
          v-model:show-codes="device.showCodes"
          :has-open-vault="isOpen"
          :theme-error="read && 'error' in read ? read.error : null"
          @open-theme="openTheme"
          @save-theme="did('save theme')"
        />
        <FillingSettings v-else-if="section === 'filling'" v-model:settings="device" :has-open-vault="isOpen" shortcut="Alt+Shift+F" />
        <AdvancedSettings v-else-if="section === 'advanced'" v-model:settings="device" :has-open-vault="isOpen" :fills="state !== 'web'" :has-passkeys="state !== 'firefox'" />
        <ManageVaults
          v-else-if="section === 'vaults'"
          :vaults="vaults"
          :removed="removed.length"
          :working="working"
          :problem="problem"
          @create="did('create')"
          @restore="did('restore')"
          @rename="rename"
          @remove="screen = 'RemoveVault'"
          @show-removed="screen = 'RemovedVaults'"
        />
        <UnlockingSettings v-else-if="section === 'unlocking'" v-model:settings="settings" :vault="vault" :is-open="isOpen" :passkey="false" @unlock="did('unlock')" @passkey="screen = 'AddPasskey'" @lock-all="did('lock all')" />
        <BackupState
          v-else-if="section === 'backup'"
          :vault="vault"
          :backup="isOpen ? { state: 'fine', exportedAt: data.backupAt } : null"
          :kit="kit"
          @unlock="did('unlock')"
          @kit="screen = 'ChangeKit'"
          @password="screen = 'ChangePassword'"
          @copies="screen = 'EarlierCopies'"
          @export="did('export')"
          @restore="did('restore')"
        />
        <MovingSettings v-else :vault="vault" @import="did('import')" @export="did('export')" @plain="screen = 'PlainExport'" />
      </Settings>
    </main>
    <output class="sr-only">{{ done }}</output>
  </PageParts>
</template>
