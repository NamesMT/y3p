<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { CopyHow, EntryView, LockAfter, Outcome, PopupProblem, Shown } from '../src/index'
import { computed, reactive, ref, shallowRef } from 'vue'
import {
  AskForEntry,
  Button,
  ChooseToFill,
  EmptyVault,
  EntryList,
  LockScreen,
  NoVault,
  OtherVault,
  PageParts,
  PopupBox,
  PopupFrame,
  Problems,
  RememberSite,
  ScannedCode,
} from '../src/index'
import { useNow } from '../src/lib/clock'
import { states } from './daily-data'

// The popup of every day with invented data, in the state that the address names: `?state=list`. A small app
// around the screens does what the real one will do. The browser tests use it, read `events`, and change `app`.

const name = new URLSearchParams(location.search).get('state')
const state = states[name ?? 'list']!
function show(state: string) {
  return location.assign(`${location.pathname}?${new URLSearchParams([
    ...new URLSearchParams(location.search),
    ['state', state],
  ])}`)
}

const events: string[] = []
Object.assign(globalThis, { events })
const note = (...event: unknown[]) => events.push(event.join(' '))

const vaults = reactive(structuredClone(state.vaults))
const current = ref(state.current ?? 1)
const isOpen = computed(() => vaults.find(({ number }) => number === current.value)?.open)

const entries = ref<EntryView[]>(state.entries ?? [])
const kind = ref<EntryType>(state.kind ?? 'code')
const query = ref(state.query ?? '')
const problems = ref<PopupProblem[]>(state.problems ?? [])
const outcome = ref<Outcome | null>(null)
Object.assign(globalThis, {
  app: { entries, query, problems, outcome },
})
const filling = ref<string | null>(null)
const remember = ref(entries.value.find(({ id }) => id === state.remember))

const lockAfter = ref<LockAfter>(30)
const wrong = ref(state.wrong ?? false)
const wait = ref(state.wait ?? 0)
const unlocking = ref(state.unlocking ?? false)
const failure = ref(state.failure)

const scanned = ref(state.scanned)
const scannedValues = ref({
  name: 'GitHub',
  account: 'alex+new@example.com',
  websites: [
    { address: 'https://github.com', subdomains: false },
  ],
})
const scannedVault = ref(1)
const saving = ref(false)

const now = useNow()
const until = ({ period }: EntryView) => (Math.floor(now.value / 1000 / period!) + 1) * period! * 1000
/** Not a real code: the same for each entry in all its time */
function codeOf({ id }: EntryView) {
  return ['101580', '084486', '290311', '837028'][Number(id.slice(1))]
    ?? String(Number(id.slice(1)) * 7919 % 1_000_000).padStart(6, '0')
}
const opened = shallowRef(new Set<string>())
const shown = computed(() => {
  const all: Record<string, Shown> = {}
  for (const entry of entries.value) {
    if (opened.value.has(entry.id) !== (!!state.showAll && entry.kind === 'code' && !entry.locked)) {
      all[entry.id] = entry.kind === 'code'
        ? {
            code: codeOf(entry),
            until: state.late
              ? 0
              : until(entry),
          }
        : { text: `mock-${entry.kind}-${'7f3a-'.repeat(20)}end` }
    }
  }
  return all
})
function turn(id: string) {
  opened.value = opened.value.symmetricDifference(new Set([id]))
}

/** What waits for the password of an entry with the extra lock */
const asked = ref<{ entry: EntryView, host?: string, run: () => void } | null>(null)
const refused = ref<string>()
function withKey(id: string, run: () => void, host?: string) {
  const entry = entries.value.find(entry => entry.id === id)!
  if (!entry.locked)
    return run()
  refused.value = undefined
  asked.value = { entry, host, run }
}
/** The password is `right`. */
function answer(password: string) {
  note('key', password)
  if (password !== 'right') {
    refused.value = 'This is not the master password of this vault.'
    return
  }
  asked.value!.run()
  asked.value = null
}

function copy(id: string, how?: CopyHow) {
  note(how === 'withCtrl'
    ? 'copyWithCtrl'
    : 'copy', id)
  const entry = entries.value.find(entry => entry.id === id)!
  outcome.value = state.refuses
    ? { id, type: 'copyFailed' }
    : {
        id,
        type: 'copied',
        until: entry.kind === 'code'
          ? until(entry)
          : null,
      }
}
function fill(id: string) {
  note('fill', id)
  filling.value = id
  setTimeout(() => {
    filling.value = null
    outcome.value = { id, type: 'filled', address: state.website! }
  }, 300)
}
if (state.asks === 'fill')
  withKey('e0', () => fill('e0'), state.website)
else if (state.asks)
  withKey('e0', () => copy('e0'))

function setLocked(number: number, open: boolean) {
  const vault = vaults.find(vault => vault.number === number)!
  vault.open = open
  if (open)
    vault.name ??= 'Personal'
}
/** The password is `right`. */
function unlock(password: string) {
  note('unlock', password, lockAfter.value)
  unlocking.value = true
  failure.value = undefined
  setTimeout(() => {
    unlocking.value = false
    wrong.value = password !== 'right'
    if (!wrong.value)
      setLocked(current.value, true)
  }, 200)
}
function switchTo(number: number) {
  note('switch', number)
  current.value = number
  wrong.value = false
  outcome.value = null
}
function save() {
  note('save', JSON.stringify(scannedValues.value), scannedVault.value)
  saving.value = true
  setTimeout(() => {
    saving.value = false
    if (state.scanned === 'failed' && events.length < 2) {
      scanned.value = 'failed'
      return
    }
    const { name, account, websites } = scannedValues.value
    entries.value = [
      ...entries.value,
      {
        ...entries.value[0]!,
        id: 'e99',
        name,
        account,
        websites,
      },
    ]
    scanned.value = undefined
    kind.value = 'code'
    outcome.value = { id: 'e99', type: 'saved', vault: 'Personal' }
  }, 200)
}
function act(problem: PopupProblem, how: string) {
  note(how, problem.type)
  problems.value = problems.value.filter(other => other !== problem)
}
</script>

<template>
  <PageParts popup>
    <main v-if="!name" class="grid justify-items-start gap-1 p-6">
      <h1 class="text-title font-650">
        The popup, every day
      </h1>
      <Button v-for="(_, other) in states" :key="other" kind="link" @click="show(String(other))">
        {{ other }}
      </Button>
    </main>
    <PopupBox v-else-if="!vaults.length">
      <NoVault @open-page="note('openPage')" />
    </PopupBox>
    <PopupBox v-else-if="!isOpen">
      <LockScreen
        v-model:lock-after="lockAfter"
        :vaults="vaults"
        :current="current"
        :wrong="wrong"
        :wait="wait"
        :unlocking="unlocking"
        :problem="failure"
        :passkey="state.passkey"
        @unlock="unlock"
        @passkey="note('passkey')"
        @switch="switchTo"
        @recover="note('recover')"
      />
    </PopupBox>
    <ScannedCode
      v-else-if="scanned"
      v-model:vault="scannedVault"
      v-model:values="scannedValues"
      :vaults="vaults"
      :website="state.website"
      :saving="saving"
      :failed="scanned === 'failed'"
      @save="save"
      @cancel="note('cancel')"
    />
    <PopupFrame
      v-else
      :key="current"
      v-model:kind="kind"
      :vaults="vaults"
      :current="current"
      @switch="switchTo"
      @scan="note('scan')"
      @open-page="note('openPage')"
      @backup="note('backup')"
      @lock="note('lock'), setLocked(current, false)"
    >
      <EntryList
        v-model:query="query"
        :entries="entries"
        :kind="kind"
        :website="state.website"
        :matching="state.matching"
        :shown="shown"
        :outcome="outcome"
        :filling="filling"
        :picks="state.picks"
        @copy="(id, how) => withKey(id, () => copy(id, how))"
        @show="id => withKey(id, () => turn(id))"
        @hide="turn"
        @fill="id => withKey(id, () => fill(id), state.website)"
      >
        <template #top>
          <ChooseToFill v-if="state.picks" :website="state.website!" :no-match="!state.matching" />
          <Problems :problems="problems" @act="act($event, 'act')" @dismiss="act($event, 'dismiss')" />
          <OtherVault v-if="state.otherVault && current === 1" :vault="vaults[1]!" :website="state.website!" @switch="switchTo" />
        </template>
        <template #empty>
          <EmptyVault :kind="kind" :vault="vaults[current - 1]!" @scan="note('scan')" @add="note('add')" />
        </template>
      </EntryList>
      <template #bottom>
        <RememberSite
          v-if="remember"
          :entry="remember"
          :website="state.website!"
          :fills="state.picks"
          @allow="note('allow'), remember = undefined"
          @once="note('once'), remember = undefined"
          @refuse="note('refuse'), remember = undefined"
        />
      </template>
    </PopupFrame>
    <AskForEntry
      v-if="asked"
      :name="asked.entry.name"
      :host="asked.host"
      vault-name="Personal"
      has-passkey
      can-use-kit
      :error="refused"
      @password="answer"
      @passkey="answer('right')"
      @kit="answer"
      @cancel="note('cancelKey'), asked = null"
    />
  </PageParts>
</template>
