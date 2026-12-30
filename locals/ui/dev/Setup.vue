<script setup lang="ts">
import type { BackupView, NewKitView, OpenProblem } from '../src/index'
import { computed, ref } from 'vue'
import { BackupState, Button, CheckKit, ChooseKit, CreateVault, ExportBackup, OpenBackup, PageParts, RestoreHere, ShowKit, SkipExport, SkipKit, Welcome } from '../src/index'
import { backups, counts, file, newKit, savedKit, then } from './setup-data'
import { chosen } from './theme'

// The first run and the way back from a backup, as the app plays them. `?screen=ShowKit` starts at one screen,
// and `state` puts it into one of its states.

const address = new URLSearchParams(location.search)
const state = address.get('state')
const screen = ref(address.get('screen') ?? 'Welcome')
/** Where Skip was pressed */
const before = ref('ShowKit')

const vault = ref('Personal')
const kit = ref<NewKitView>(newKit(state === 'strict'
  ? 'strict'
  : 'normal'))
/** It exists, whether or not the user has it. */
const hasKit = ref(!['noKit', 'none'].includes(state ?? ''))
const kitSaved = ref(!['noKit', 'none'].includes(state ?? ''))
const entries = ref(screen.value === 'ExportBackup' && state !== 'empty'
  ? 16
  : 0)
const isExported = ref(false)
const separate = ref(false)
const working = ref(false)
const result = ref<{ state: 'saved' | 'handed', file: string } | null>(state === 'saved' || state === 'handed'
  ? { state, file }
  : null)
const opened = ref<string | null>(state === 'noFile'
  ? null
  : file)
const strict = ref(state === 'strict')
const openProblem = ref<OpenProblem | null>(state === 'wrong' || state === 'damaged'
  ? state
  : null)
const failure = state === 'failed'
  ? 'There is no space left on this device. Free some, then try again.'
  : undefined
const exportProblem = ref(failure)
/** The last thing that the app would do with what was typed. */
const done = ref('')

const backup = computed<BackupView>(() => {
  if (state && state in backups)
    return backups[state]!
  return isExported.value
    ? { state: 'fine', exportedAt: then }
    : { state: 'none', kitSaved: kitSaved.value }
})

/** As long as the work of the core takes */
async function work(next: () => void) {
  working.value = true
  await new Promise(resolve => setTimeout(resolve, 200))
  working.value = false
  next()
}

function create(options: { name: string, password: string, separate: boolean }) {
  vault.value = options.name
  separate.value = options.separate
  done.value = `created with ${options.password.length} characters`
  work(() => screen.value = 'ChooseKit')
}

function make(kind: 'normal' | 'strict') {
  kit.value = newKit(kind)
  kitSaved.value = false
  work(() => screen.value = 'ShowKit')
}

function skipKit(from: string) {
  hasKit.value = from === 'ShowKit'
  before.value = from
  screen.value = 'SkipKit'
}

function endKit(isSaved: boolean) {
  kitSaved.value = isSaved
  screen.value = 'Home'
}

function exportFile() {
  exportProblem.value = undefined
  work(() => {
    // The second try fails.
    if (state === 'handed') {
      exportProblem.value = 'There is no space left on this device. Free some, then try again.'
      return
    }
    isExported.value = kitSaved.value
    result.value = { state: 'saved', file }
  })
}

/** The first file is another one. */
function checkFile() {
  const isFirst = !exportProblem.value
  exportProblem.value = undefined
  work(() => {
    if (isFirst)
      exportProblem.value = `The file that you chose is not the one that y3p just exported, or it is not complete. Choose ${file}, or export again.`
    else
      result.value = { state: 'saved', file }
  })
}

function openWith(kind: 'kit' | 'password', typed: string) {
  done.value = kind
  openProblem.value = null
  work(() => {
    if (state === 'wrong')
      openProblem.value = state
    // One that is typed whole and is not that of the drawing
    else if (kind === 'kit' && !typed.toUpperCase().startsWith('2G008'))
      openProblem.value = 'mistyped'
    else
      screen.value = 'RestoreHere'
  })
}
</script>

<template>
  <PageParts>
    <Welcome v-if="screen === 'Welcome'" v-model:look="chosen.look" :mode="chosen.mode" @create="screen = 'CreateVault'" @restore="screen = 'OpenBackup'" />
    <CreateVault
      v-else-if="screen === 'CreateVault'"
      :kind="state === 'passwords' ? 'passwords' : 'first'"
      :name="state === 'passwords' ? 'Passwords' : 'Personal'"
      device="Laptop"
      :working="working"
      :problem="failure"
      @create="create"
      @back="screen = 'Welcome'"
    />
    <ChooseKit v-else-if="screen === 'ChooseKit'" :vault="vault" :first-run="state !== 'later'" :can-cancel="state === 'later'" :working="working" @make="make" @skip="skipKit('ChooseKit')" @cancel="screen = 'Home'" />
    <ShowKit v-else-if="screen === 'ShowKit'" :vault="vault" :kit="kit" @saved="screen = 'CheckKit'" @skip="skipKit('ShowKit')" />
    <CheckKit v-else-if="screen === 'CheckKit'" :vault="vault" :kit="kit" first-run :working="working" @checked="work(() => endKit(true))" @back="screen = 'ShowKit'" />
    <SkipKit v-else-if="screen === 'SkipKit'" :vault="vault" :old-kit="state?.startsWith('replaced') ? '7M2K' : undefined" :old-is-strict="state === 'replacedStrict'" @back="screen = before" @skip="endKit(false)" />
    <ExportBackup
      v-else-if="screen === 'ExportBackup'"
      :vault="vault"
      :entries="entries"
      :kit="kitSaved ? kit : null"
      :can-check="state !== 'download'"
      :working="working"
      :problem="exportProblem"
      :result="result"
      @export="exportFile"
      @choose="checkFile"
      @kit="screen = 'ChooseKit'"
      @add="screen = 'Home'"
      @skip="screen = 'SkipExport'"
      @done="screen = 'Home'"
    />
    <SkipExport v-else-if="screen === 'SkipExport'" :vault="vault" @back="screen = 'ExportBackup'" @skip="screen = 'Home'" />
    <OpenBackup
      v-else-if="screen === 'OpenBackup'"
      :file="opened"
      kit-id="7M2K"
      :strict="strict"
      :working="working"
      :problem="openProblem"
      @choose="opened = file; openProblem = null; done = 'choose'"
      @scan="done = 'scan'"
      @kit="code => openWith('kit', code)"
      @password="password => openWith('password', password)"
      @another-kit="strict = false"
      @cancel="screen = 'Welcome'"
    />
    <RestoreHere
      v-else-if="screen === 'RestoreHere'"
      :vault="vault"
      :saved-at="then"
      :counts="counts"
      device="Laptop"
      :needs-password="state !== 'strict'"
      :working="working"
      @restore="choice => { done = `restored on ${choice.device}`; work(() => screen = 'Home') }"
      @cancel="screen = 'Welcome'"
    />
    <!-- In the app, this is the list of entries and the settings. -->
    <main v-else class="mx-auto grid max-w-155 gap-4 p-6">
      <h1 class="text-title font-650">
        {{ vault }}
      </h1>
      <BackupState :vault="vault" :backup="backup" :kit="hasKit ? savedKit : null" @kit="screen = 'ChooseKit'" @export="screen = 'ExportBackup'" @restore="screen = 'OpenBackup'" />
      <div class="flex flex-wrap items-center gap-2.5">
        <Button kind="quiet" @click="entries++">
          Add an entry
        </Button>
        <span>{{ entries }} entries</span>
      </div>
      <p v-if="separate">
        A separate passwords vault comes next.
      </p>
    </main>
    <output class="sr-only">{{ done }}</output>
  </PageParts>
</template>
