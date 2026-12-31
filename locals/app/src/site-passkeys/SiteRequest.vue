<script setup lang="ts">
import type { VaultView } from '@local/ui'
import type { Locked } from '../useLocked'
import type { Unlocked } from '../useUnlock'
import type { Vaults } from '../vault/client'
import type { WaitingCall } from './types'
import type { SiteChannel } from './useSiteCall'
import { CreatePasskey, PasskeyEnded, PasskeyExists, PasskeyLocked, SignInWithPasskey } from '@local/ui'
import { computed, ref, watch } from 'vue'
import { useUnlock } from '../useUnlock'
import { useSiteCall } from './useSiteCall'

/** The request of a website for a passkey, with all that it needs from the user. Beside `Locked`, which has the question who they are. */
const { vaults, locked, waiting, channel, signsAtOnce } = defineProps<{
  vaults: Vaults
  locked: Locked
  waiting: WaitingCall
  channel: SiteChannel
  /** The user has clicked for that already, and knows the website: nothing is asked if there is no choice. */
  signsAtOnce?: boolean
}>()
const emit = defineEmits<{ recover: [vault: number] }>()

const request = useSiteCall(vaults, locked, waiting, channel)
const { website, topWebsite, step, working, problem, passkeys, existing, offers, userName, hasEarlier, verification, locked: lockedVaults } = request

const chosen = ref<number>()
/** That one stays the current one until everything is done, also when it is open already. */
const opening = ref<number>()
const current = computed((): VaultView | null => vaults.views.value.find(({ number }) => number === opening.value)
  ?? lockedVaults.value.find(({ number }) => number === chosen.value)
  ?? lockedVaults.value[0]
  ?? null)
const { state: unlocking, withPassword, withPasskey } = useUnlock(vaults, current, () => {}, { opened: request.opened })
/** Starts it at once: a passkey needs the click. */
async function unlock(start: () => Promise<Unlocked>) {
  opening.value = current.value!.number
  request.unlocking.value = true
  try {
    await start()
  }
  finally {
    opening.value = undefined
    request.unlocking.value = false
  }
}

const stop = watch(step, (step) => {
  if (!step)
    return
  const [only, ...others] = passkeys.value
  if (signsAtOnce && step === 'signIn' && !others.length && !waiting.asker.topOrigin)
    void request.signIn(only!)
  queueMicrotask(() => stop())
}, { immediate: true })
</script>

<template>
  <SignInWithPasskey
    v-if="step === 'signIn'" :website="website" :top-website="topWebsite" :passkeys="passkeys" :verification="verification"
    :working="working" :problem="problem?.()" @sign-in="request.signIn" @browser="request.toBrowser" @cancel="request.cancel"
  />
  <PasskeyExists v-else-if="step === 'exists'" :website="website" :top-website="topWebsite" :entry="existing!" @done="request.leaveExisting" @browser="request.toBrowser" />
  <CreatePasskey
    v-else-if="step === 'create'" :website="website" :top-website="topWebsite" :user-name="userName" :companion="offers![0]!.companion" :earlier="hasEarlier"
    :vaults="offers!.map(({ vault }) => vault)" :working="working" :problem="problem?.()" @create="request.create" @browser="request.toBrowser" @cancel="request.cancel"
  />
  <PasskeyLocked
    v-else-if="step === 'locked' && current" :key="unlocking.lastLock" v-model:lock-after="unlocking.lockAfter" :website="website" :top-website="topWebsite"
    :vaults="lockedVaults" :current="current.number" :unlocking="unlocking.working" :wrong="unlocking.wrong" :wait="unlocking.wait" :problem="unlocking.problem" :passkey="unlocking.passkey"
    @unlock="password => unlock(() => withPassword(password))" @passkey="unlock(withPasskey)" @switch="number => chosen = number"
    @recover="emit('recover', current.number)" @browser="request.toBrowser" @cancel="request.cancel"
  />
  <PasskeyEnded v-else-if="step === 'time' || step === 'pageGone' || step === 'savedOnly'" :website="website" :why="step" @close="channel.close" />
</template>
