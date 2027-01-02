<script setup lang="ts">
import type { CloudType, PairingView, StorageType, SyncFailure } from '../src/index'
import { computed, ref } from 'vue'
import { AddDevice, CLOUDS, ConfirmAccess, ConnectSync, Devices, failureText, GoingEntries, JoinVault, MoveSync, PageParts, Settings, StopSync, SyncSettings, UpdateCodes } from '../src/index'
import { devices, followers, going, lines, removals } from './sync-data'

// Sync, as the app plays it. `?screen=ConnectSync` shows one screen, and `state` puts it into one of its states.

const address = new URLSearchParams(location.search)
const state = address.get('state') ?? ''
const screen = ref(address.get('screen') ?? 'SyncSettings')
const section = ref<'sync'>('sync')
/** The last thing that the app would do, with what was typed. */
const done = ref('')
const working = ref(false)

const problem = ref<SyncFailure | 'denied' | null>(state === 'refused' || state === 'denied'
  ? state
  : null)
const isConnected = ref(state === 'done')
/** With it, a state begins with `drive` or `oneDrive`. */
const ACCOUNT = 'alex@example.com'
const storage = computed<StorageType>(() => state.startsWith('drive')
  ? 'googleDrive'
  : state.startsWith('oneDrive')
    ? 'oneDrive'
    : state.startsWith('s3')
      ? 's3'
      : 'server')
const place = computed(() => ({
  server: 'https://y3p.example.org',
  s3: 'https://s3.example.org/vaults',
  googleDrive: `Google Drive (${ACCOUNT})`,
  oneDrive: `OneDrive (${ACCOUNT})`,
})[storage.value])
const found = ref<{ type: StorageType, address: string } | null>(['drive', 'oneDrive'].includes(state)
  ? { type: storage.value, address: ACCOUNT }
  : ['found', 'strict'].includes(state)
      ? { type: 'server', address: 'https://y3p.example.org' }
      : null)
const isStrict = ref(state === 'strict')
const failure = computed(() => state === 'failed'
  ? failureText('offline', 'server')
  : null)

function pairing(): PairingView {
  return {
    code: `y3p-pair:${'WTNQQwACAQGk7Wq2ZpR9x'.repeat(12)}`,
    password: '7M2KP-Q4XZT',
    ends: storage.value !== 'server'
      ? null
      : Date.now() + (state === 'over'
        ? -1000
        : 9 * 60_000 + 30_000),
  }
}
const made = ref(state === 'making' || state === 'failed'
  ? null
  : pairing())

const followed = ref<{ type: StorageType, address: string, isSame: boolean } | null>(state === 'driveFollow'
  ? { type: storage.value, address: ACCOUNT, isSame: false }
  : ['follow', 'sameKey'].includes(state)
      ? { type: 's3', address: 'https://s3.example.org/vaults', isSame: state === 'sameKey' }
      : null)
const update = ref<PairingView & { device: string | null } | null>(['code', 'over', 's3Code', 'driveCode'].includes(state)
  ? {
      ...pairing(),
      device: storage.value === 'server'
        ? 'b2'
        : null,
    }
  : null)

/** Never a secret, only what it would be used for */
function act(what: string, next = () => {}) {
  done.value = what
  working.value = true
  setTimeout(() => {
    working.value = false
    next()
  }, 200)
}
</script>

<template>
  <PageParts>
    <ConnectSync
      v-if="screen === 'ConnectSync'"
      vault="Personal"
      :is-website="state === 'website'"
      :from="state === 'move' ? 'https://s3.example.org/vaults' : null"
      :same-server="state === 'like' ? [{ number: 2, name: 'Passwords', address: 'https://y3p.example.org' }] : []"
      :clouds="['googleDrive', 'oneDrive']"
      not-backed-up
      :working="working"
      :problem="problem"
      :is-done="isConnected"
      @connect="choice => act(`connect ${choice.type}`, () => isConnected = true)"
      @add-device="screen = 'AddDevice'"
      @done="screen = 'SyncSettings'"
      @cancel="screen = 'SyncSettings'"
    />
    <AddDevice
      v-else-if="screen === 'AddDevice'"
      vault="Personal"
      :storage="storage"
      :pairing="made"
      :problem="failure"
      @copy="act('copy')"
      @save="act('save')"
      @again="act('again')"
      @done="screen = 'SyncSettings'"
    />
    <JoinVault
      v-else-if="screen === 'JoinVault'"
      :clouds="['googleDrive', 'oneDrive']"
      :is-website="state === 'website'"
      :found="found"
      :strict="isStrict"
      device="Chrome on Linux"
      :working="working"
      :wrong="state === 'wrong' ? 'pairing' : null"
      :problem="failure"
      @file="act('file')"
      @open="choice => act(`open ${choice.type}`, () => found = choice.type in CLOUDS ? { type: choice.type as CloudType, address: ACCOUNT } : { type: choice.type === 's3' ? 's3' : 'server', address: 'https://y3p.example.org' })"
      @join="({ password, kit }, device) => act(`join as ${device} with ${[password && 'password', kit && 'kit'].filter(Boolean).join(' and ')}`)"
      @back="found = null"
      @cancel="act('cancel')"
    />
    <GoingEntries
      v-else-if="screen === 'GoingEntries'"
      vault="Personal"
      :going="going(state === 'erased' ? 'erased' : state === 'tooLarge' ? 'mixed' : 'trashed')"
      :too-large="state === 'tooLarge'"
      :working="working"
      @answer="keep => act(`keep ${keep.join(' ')}`)"
      @later="act('later')"
    />
    <Devices
      v-else-if="screen === 'Devices'"
      vault="Personal"
      :storage="storage"
      :old="state === 's3' ? 's3' : state === 'drive' ? 'oneDrive' : null"
      :devices="state === 'asking' || failure ? null : devices"
      :removed="removals[state]"
      :working="working"
      :problem="failure"
      @remove="ids => act(`remove ${ids.join()}`)"
      @trust="act('trust')"
      @add="screen = 'AddDevice'"
      @again="act('again')"
      @done="screen = 'SyncSettings'"
    />
    <StopSync
      v-else-if="screen === 'StopSync'"
      vault="Personal"
      :storage="storage"
      not-backed-up
      :old="state === 'old' ? 'https://s3.example.org/vaults' : null"
      :working="working"
      :problem="failure"
      @stop="how => act(`stop ${how}`)"
      @cancel="screen = 'SyncSettings'"
    />
    <MoveSync
      v-else-if="screen === 'MoveSync'"
      vault="Personal"
      :storage="storage"
      :address="place"
      :is-moving="state === 'moving'"
      :starts-with-code="['code', 'wrong'].includes(state)"
      :found="followed"
      :working="working"
      :wrong="state === 'wrong' ? 'code' : null"
      :problem="failure"
      @other="screen = 'ConnectSync'"
      @give="screen = 'UpdateCodes'"
      @key="act('key')"
      @address="address => act(`address ${address}`)"
      @open="(code, password) => act(`open ${code} ${password}`, () => followed = { type: 'server', address: 'https://y3p.example.org', isSame: false })"
      @follow="act('follow')"
      @back="followed = null"
      @cancel="screen = 'SyncSettings'"
    />
    <UpdateCodes
      v-else-if="screen === 'UpdateCodes'"
      vault="Personal"
      :storage="storage"
      :is-done="['', 's3', 'drive', 'oneDrive'].includes(state)"
      :devices="state === 'alone' ? [] : followers"
      :given="update"
      :working="working"
      :problem="failure"
      @make="device => act(`make ${device}`, () => update = { ...pairing(), device })"
      @copy="act('copy')"
      @done="screen = 'SyncSettings'"
    />
    <ConfirmAccess
      v-else-if="screen === 'ConfirmAccess'"
      vault="Personal"
      :what="['kit', 'strict', 'noKit'].includes(state) ? 'kit' : 'password'"
      :no-kit="state === 'noKit'"
      kit-id="7M2K"
      :strict="state === 'strict'"
      :working="working"
      :problem="['failed', 'newer'].includes(state) ? 'Try again, or set another one.' : undefined"
      :problem-title="state === 'newer' ? 'Update y3p' : undefined"
      @confirm="typed => act(`confirm ${typed.length}`)"
      @seen="act('seen')"
      @another="act('another')"
      @later="act('later')"
    />
    <main v-else class="min-h-dvh flex flex-col">
      <h1 class="sr-only">
        Settings
      </h1>
      <Settings v-model:section="section" fills vault="Personal">
        <SyncSettings
          vault="Personal"
          :open="state !== 'locked'"
          :sync="lines[state || 'synced'] ?? null"
          :entries="{ e1: 'GitHub', e2: 'Google' }"
          @unlock="act('unlock')"
          @connect="screen = 'ConnectSync'"
          @now="act('now')"
          @add-device="screen = 'AddDevice'"
          @confirm="screen = 'ConfirmAccess'"
          @review="screen = 'GoingEntries'"
          @allow="act('allow')"
          @sign-in="act('sign in')"
          @join="screen = 'JoinVault'"
          @dismiss="type => act(`dismiss ${type}`)"
          @devices="screen = 'Devices'"
          @trust="ids => act(`trust ${ids.join()}`)"
          @rename="name => act(`rename ${name}`)"
          @stop="screen = 'StopSync'"
          @move="screen = 'MoveSync'"
          @update-codes="screen = 'UpdateCodes'"
          @leave-old="files => act(`leave old ${files}`)"
        />
      </Settings>
    </main>
    <output id="done" hidden>{{ done }}</output>
  </PageParts>
</template>
