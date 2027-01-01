<script setup lang="ts">
import type { DeviceSettings, EntryView, FittingPasskey, LockAfter } from '../src/index'
import { reactive, ref } from 'vue'
import {
  AskForEntry,
  Button,
  CreatePasskey,
  EntryDetail,
  EntryForm,
  EntryList,
  FillingSettings,
  LockEntry,
  newValues,
  PageParts,
  PasskeyEnded,
  PasskeyExists,
  PasskeyHere,
  PasskeyLocked,
  PasskeySignal,
  SaveLogin,
  SignInWithPasskey,
  SitePasskeysSwitch,
  Trash,
} from '../src/index'
import { bank } from './locked-data'
import { creations, endings, logins, passkeyStates, popup, requests } from './site-passkeys.data'
import { vaults } from './vaults-data'

const chosen = new URLSearchParams(location.search).get('state')
const state = chosen?.replace(/^related-/, '')
const inPopup = popup.find(name => state === `popup-${name}`)
const typed = logins.find(name => state === `login-${name}`)
const ended = endings.find(name => name === state)
const topWebsite = { host: 'shop.example.org', domain: 'example.org' }
const website = chosen?.startsWith('related-')
  ? { ...topWebsite, relatedRpId: 'example.com' }
  : state === 'long'
    ? { host: `${'very-long.'.repeat(9)}example.co.uk`, domain: 'example.co.uk' }
    : { host: 'login.example.com', domain: 'example.com' }
const account = state === 'long'
  ? `${'alex'.repeat(30)}@example.com`
  : 'alex@example.com'
const login: EntryView = {
  ...bank,
  id: '10',
  name: 'Example Bank',
  account,
  locked: false,
  sealed: [],
  websites: [
    { address: 'https://example.com', subdomains: true },
  ],
}
const passkey = {
  rpId: 'example.com',
  credentialId: 'YWJj',
  userHandle: 'MTIz',
  userName: account,
  displayName: 'Alex',
  createdAt: Date.UTC(2026, 8, 12, 12),
  isUnknown: state === 'unknown',
}
const entry: EntryView = {
  ...login,
  id: '11',
  sitePasskey: passkey,
  hasPassword: state === 'both',
  locked: state === 'lockedForm',
}
const reported = state === 'signal-details'
  ? [
      entry,
      {
        ...entry,
        id: '12',
        name: 'Second passkey',
        sitePasskey: { ...passkey, credentialId: 'ZGVm', userName: '' },
      },
    ]
  : [entry]
const personal = vaults[0]!
const open = ref([
  personal,
  { ...personal, number: 2, name: 'Work' },
])
const passkeys = reactive<FittingPasskey[]>([
  {
    vault: 1,
    vaultName: null,
    entry,
  },
])
if (state === 'choose') {
  passkeys[0]!.vaultName = personal.name
  passkeys.push({
    vault: 2,
    vaultName: 'Work',
    entry: {
      ...entry,
      account: 'work@example.com',
      locked: true,
      sitePasskey: { ...passkey, userName: 'work@example.com', credentialId: 'ZGVm' },
    },
  })
}
const lockAfter = ref<LockAfter>(30)
const device = ref<DeviceSettings>({
  showCodes: false,
  rememberWebsites: true,
  fillFromMenu: false,
  clearAfter: 30,
  buttonDelay: 500,
  hideAfter: 30,
  passwordReminder: 7,
})
const everywhere = ref(state === 'enabled')
const lockTogether = ref(true)
const showingLogin = state === 'login' || state === 'loginForm'
const shown = showingLogin ? login : entry
const companions = showingLogin
  ? [entry]
  : [login]
const events: unknown[] = []
Object.assign(globalThis, {
  events,
  lockPersonal() {
    open.value.shift()
    passkeys.shift()
  },
})
function go(state: string) {
  const query = new URLSearchParams(location.search)
  query.set('state', state)
  location.assign(`?${query}`)
}
function note(...event: unknown[]) {
  events.push(event)
}
</script>

<template>
  <PageParts>
    <SignInWithPasskey
      v-if="requests.some(name => state === name)" :website="website" :passkeys="passkeys"
      :top-website="state === 'frame' ? topWebsite : null"
      :working="state === 'working'" :problem="state === 'failed' ? 'The vault is locked.' : undefined"
      @sign-in="key => note('signIn', key.vault, key.entry.id)" @browser="note('browser')" @cancel="note('cancel')"
    />
    <CreatePasskey
      v-else-if="creations.some(name => state === name)" :website="website" :user-name="account"
      :offers="(state === 'create' || state === 'companion' ? open : [personal]).map(vault => ({
        vault, companion: state === 'companion' && vault.number === 1 ? { ...login, locked: true } : null,
      }))" :earlier="state === 'earlier'" :working="state === 'saving'" :problem="state === 'notSaved' ? 'The disk is full.' : undefined"
      @create="note('create', $event)" @browser="note('browser')" @cancel="note('cancel')"
    />
    <PasskeyExists v-else-if="state === 'exists'" :website="website" :entry="entry" @browser="note('browser')" @done="note('done')" />
    <PasskeyEnded v-else-if="ended" :website="website" :why="ended" @close="note('close')" />
    <PasskeyLocked
      v-else-if="state === 'locked'" v-model:lock-after="lockAfter" :website="website" :vaults="[{ ...personal, open: false }]" :current="1"
      @unlock="note('unlock')" @browser="note('browser')" @recover="note('recover')" @cancel="note('cancel')"
    />
    <main v-else class="mx-auto min-h-dvh max-w-140 flex flex-col">
      <h1 :class="state ? 'sr-only' : 'p-4 text-title'">
        Passkeys for websites
      </h1>
      <nav v-if="!state" class="flex flex-wrap gap-4 p-4">
        <Button v-for="name in passkeyStates" :key="name" kind="link" @click="go(name)">
          {{ name }}
        </Button>
      </nav>
      <PasskeySignal
        v-else-if="state === 'signal-missing' || state === 'signal-details'" :website="website" :entries="reported"
        :details="state === 'signal-details' ? { name: 'new-alex@example.com', displayName: 'Alex Q' } : undefined"
        @review="note('review', $event)" @dismiss="note('dismiss')"
      />
      <SaveLogin
        v-else-if="typed" :website="`https://${website.host}`" :account="account" :state="typed === 'new' ? 'choose' : typed"
        :entries="typed === 'choose' ? [{ entry: login, number: 1, vault: 'Personal' }] : []"
        @update="(...chosen) => note('update', chosen)" @add="note('add')" @dismiss="note('dismiss')"
      />
      <template v-else-if="inPopup">
        <PasskeyHere :website="website" :state="inPopup" @sign-in="note('signIn')" @reload="note('reload')" />
        <EntryList v-if="inPopup !== 'missed'" :entries="[entry, login]" kind="password" @open="note('open', $event)" @copy="note('copy', $event)" />
      </template>
      <AskForEntry v-else-if="state === 'verify'" :website="website" vault-name="Personal" has-passkey @passkey="note('passkey')" @password="note('password')" @cancel="note('cancel')" />
      <LockEntry
        v-else-if="state === 'lockPasskey' || state === 'lockLogin'" v-model:lock-together="lockTogether" :name="entry.name" vault-name="Personal"
        :companion="state === 'lockPasskey' ? 'passkey' : 'password'" @password="note('password', lockTogether)" @cancel="note('cancel')"
      />
      <EntryList v-else-if="state === 'list'" :entries="[entry, login]" kind="password" has-pages @open="note('open', $event)" @copy="note('copy', $event)" />
      <EntryForm
        v-else-if="state === 'form' || state === 'loginForm' || state === 'lockedForm'" kind="password" :entry="shown" :companions="companions" :vaults="open" :vault="1"
        :values="{ ...newValues(), name: shown.name, account, websites: shown.websites }" :website-address="() => null" :can-cover-subdomains="() => false"
        @show="(what, done) => { note('show', what); done('') }" @save="note('save', $event)" @trash="note('trash')"
      />
      <Trash v-else-if="state === 'trash'" :entries="[{ ...entry, inTrashSince: Date.UTC(2026, 10, 1) }]" :due="[]" @restore="note('restore', $event)" />
      <div v-else-if="['settings', 'enabled', 'refused'].includes(state)" class="grid gap-5 px-edge py-5">
        <FillingSettings v-model:settings="device" has-open-vault>
          <SitePasskeysSwitch v-model:everywhere="everywhere" :permission-refused="state === 'refused'" />
        </FillingSettings>
      </div>
      <EntryDetail v-else :entry="shown" :companions="state === 'both' ? [] : companions" movable @open="note('open', $event.id)" @edit="note('edit')" />
    </main>
  </PageParts>
</template>
