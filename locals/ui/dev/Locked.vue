<script setup lang="ts">
import type { HistoryField } from '@y3p/core'
import type { State } from './locked-data'
import { computed, ref } from 'vue'
import { AskForEntry, Button, EarlierVersions, EntryDetail, EntryForm, LockEntry, newValues, PageParts, RemoveLock } from '../src/index'
import { bank, lockedStates, versions, versionsAfter } from './locked-data'

// Everything about the extra lock of entries, in the state that the address names: `?state=ask`. The password is
// `right`, or `right but much longer`.

const name = new URLSearchParams(location.search).get('state')
const state = ref<State>(lockedStates[name ?? 'ask']!)
const entry = computed(() => state.value.entry ?? bank)
function go(to: string) {
  return location.assign(`${location.pathname}?${new URLSearchParams([
    ...new URLSearchParams(location.search),
    ['state', to],
  ])}`)
}

const events: string[] = []
Object.assign(globalThis, { events })
const note = (...event: unknown[]) => events.push(event.join(' '))

const isAsking = ref(!['entry', 'versions', 'form'].includes(state.value.shows))
const isBusy = ref(false)
const error = ref(state.value.error)
const problem = ref(state.value.problem)
const result = ref(state.value.result ?? null)
/** Runs after a right answer */
let next: () => void = () => {
  if (state.value.shows === 'lock')
    result.value = { unsealedCopies: 0, copies: [] }
  else
    isAsking.value = false
}
function answer(way: string, typed = '') {
  note(way, typed)
  error.value = problem.value = undefined
  isBusy.value = true
  setTimeout(() => {
    isBusy.value = false
    if (way === 'password' && !typed.startsWith('right'))
      error.value = lockedStates.wrong!.error
    else if (way === 'passkey')
      error.value = 'Chrome got no answer. You can try again.'
    else
      next()
  }, 100)
}
function cancel() {
  note('cancel')
  isAsking.value = false
}
function ask(then: () => void) {
  error.value = undefined
  next = () => {
    isAsking.value = false
    then()
  }
  isAsking.value = true
}
/** In what stands behind a dialog */
const isEntry = computed(() => ['entry', 'versions', 'form'].includes(state.value.shows))
const shown = ref<{ text: string } | null>(null)
const shownVersion = ref<{ field: HistoryField, id: string, text: string } | null>(null)
const values = {
  ...newValues(),
  name: bank.name,
  account: bank.account!,
  websites: bank.websites,
  hue: bank.hue,
  icon: bank.icon,
}
</script>

<template>
  <PageParts>
    <main class="min-h-dvh flex flex-col">
      <h1 class="sr-only">
        The extra lock
      </h1>
      <nav v-if="!name" aria-label="States" class="flex flex-wrap gap-x-5 gap-y-1 p-6">
        <Button v-for="(_, other) in lockedStates" :key="other" kind="link" @click="go(String(other))">
          {{ other }}
        </Button>
      </nav>
      <div v-else-if="!isEntry" class="p-5">
        <Button id="open" kind="quiet" @click="isAsking = true">
          Open
        </Button>
      </div>
      <EntryDetail
        v-else-if="state.shows === 'entry'"
        :entry="entry"
        :shown="shown"
        :unreadable="state.unreadable"
        movable
        @show="ask(() => shown = { text: 'mock-Password-41' })"
        @hide="shown = null"
        @copy="ask(() => note('copied'))"
        @lock-rest="ask(() => note('locked the rest'))"
        @remove-lock="note('remove')"
      />
      <EarlierVersions
        v-else-if="state.shows === 'versions'"
        :entry="entry"
        :fields="entry.locked ? versions : versionsAfter"
        :shown="shownVersion"
        @show="(field, id) => ask(() => shownVersion = { field, id, text: 'mock-Password-17' })"
        @hide="shownVersion = null"
      />
      <EntryForm
        v-else
        kind="password"
        :entry="entry"
        :values="values"
        :vaults="[]"
        :vault="1"
        :website-address="() => null"
        :can-cover-subdomains="() => false"
        @show="(what, done) => ask(() => done(what === 'notes' ? 'Ask Mai.' : 'mock-Password-41'))"
        @change="changes => note('change', JSON.stringify(changes))"
        @close="note('close')"
      />
    </main>
    <template v-if="name && isAsking">
      <LockEntry
        v-if="state.shows === 'lock'"
        :name="entry.name"
        vault-name="Personal"
        can-use-kit
        :is-busy="isBusy || state.isFinal"
        :is-final="state.isFinal"
        :error="error"
        :problem="problem"
        :result="result"
        @password="password => answer('password', password)"
        @kit="code => answer('kit', code)"
        @passkey="answer('passkey')"
        @delete-copies="note('delete'), result = { unsealedCopies: 0, copies: [] }"
        @done="note('done'), isAsking = false"
        @cancel="cancel"
      />
      <RemoveLock
        v-else-if="state.shows === 'remove'"
        :name="entry.name"
        vault-name="Personal"
        :has-conflict="entry.conflicts.length > 0"
        can-use-kit
        :is-busy="isBusy"
        :error="error"
        :problem="problem"
        @password="password => answer('password', password)"
        @kit="code => answer('kit', code)"
        @passkey="answer('passkey')"
        @versions="note('versions')"
        @cancel="cancel"
      />
      <AskForEntry
        v-else
        :name="entry.name"
        :host="state.host"
        :count="state.count"
        :only-kit="state.onlyKit"
        vault-name="Personal"
        :has-passkey="state.hasPasskey"
        can-use-kit
        :is-busy="isBusy"
        :error="error"
        @password="password => answer('password', password)"
        @kit="code => answer('kit', code)"
        @passkey="answer('passkey')"
        @cancel="cancel"
      />
    </template>
  </PageParts>
</template>
