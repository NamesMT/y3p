<script setup lang="ts">
import type { Sync } from '../useSync'
import type { Vaults } from '../vault/client'
import { AddDevice, AskPassword, ConfirmAccess, ConnectSync, Devices, GoingEntries, JoinVault, MoveSync, StopSync, UpdateCodes, whereText } from '@local/ui'
import { computed, useTemplateRef } from 'vue'
import { platform } from '../platform'
import { clouds } from '../sync/sign-in'

/** The page of `sync.step`. */
const { sync, vaults } = defineProps<{ sync: Sync, vaults: Vaults }>()
const { step, working, problem, connectProblem, wrongJoin, wrongMove } = sync

const input = useTemplateRef('input')
function take() {
  const { files } = input.value!
  if (files?.[0])
    void sync.takeFile(files[0])
  // So that the same file can be chosen again.
  input.value!.value = ''
}

const isBackedUp = computed(() => {
  const now = step.value
  return !!now && 'number' in now && vaults.views.value.find(({ number }) => number === now.number)?.backup.state === 'fine'
})
const kit = computed(() => step.value?.type === 'access'
  ? vaults.kit(step.value.number).value
  : null)
</script>

<template>
  <AskPassword
    v-if="step?.type === 'ask'"
    :vault="step.name"
    :working="working"
    :problem="problem?.text"
    @check="sync.checkOwner"
    @cancel="sync.leave"
  />
  <ConnectSync
    v-else-if="step?.type === 'connect'"
    :key="step.number"
    :vault="step.name"
    :from="step.from"
    :clouds="clouds()"
    :is-website="platform.isWebsite"
    :same-server="sync.onServer(step.number)"
    :not-backed-up="!isBackedUp"
    :working="working"
    :problem="connectProblem"
    :is-done="step.isDone"
    @connect="sync.connect"
    @add-device="sync.addDevice(step.number)"
    @done="sync.leave"
    @cancel="sync.cancelConnect"
  />
  <AddDevice
    v-else-if="step?.type === 'addDevice'"
    :vault="step.name"
    :storage="step.storage"
    :pairing="step.pairing"
    :problem="problem"
    @copy="sync.copyCode"
    @save="sync.saveCode"
    @again="sync.addDevice(step.number)"
    @done="sync.leave"
  />
  <template v-else-if="step?.type === 'join'">
    <input ref="input" type="file" accept=".txt,text/plain" hidden @change="take">
    <JoinVault
      :key="step.round"
      :found="step.joining && { type: step.joining.storage, address: step.joining.account?.name || step.joining.address }"
      :clouds="clouds()"
      :is-website="platform.isWebsite"
      :strict="step.isStrict"
      :device="step.device"
      :code="step.code"
      :working="working"
      :wrong="wrongJoin"
      :problem="problem"
      @file="input?.click()"
      @open="sync.find"
      @join="sync.join"
      @back="sync.backToFind"
      @cancel="sync.leave"
    />
  </template>
  <Devices
    v-else-if="step?.type === 'devices'"
    :vault="step.name"
    :storage="step.storage"
    :old="step.old"
    :devices="step.devices"
    :removed="step.removed"
    :working="working"
    :problem="problem"
    @remove="sync.removeDevices"
    @trust="sync.trust(step.number, step.changed)"
    @add="sync.addDevice(step.number)"
    @again="sync.showDevices(step.number)"
    @done="sync.leave"
  />
  <MoveSync
    v-else-if="step?.type === 'move'"
    :vault="step.name"
    :storage="step.storage"
    :address="step.address"
    :is-moving="step.isMoving"
    :starts-with-code="step.isFollowing"
    :found="step.found && { ...step.found, address: step.found.account?.name || step.found.address }"
    :working="working"
    :wrong="wrongMove"
    :problem="problem"
    @other="sync.startConnect(step.number, step.address)"
    @give="sync.showUpdates(step.number)"
    @key="login => sync.changeLogin({ type: 's3', ...login })"
    @address="address => sync.changeLogin({ type: 'server', address })"
    @open="sync.openUpdate"
    @follow="sync.follow"
    @back="sync.backToMove"
    @cancel="sync.leave"
  />
  <UpdateCodes
    v-else-if="step?.type === 'updates'"
    :vault="step.name"
    :storage="step.storage"
    :is-done="step.isDone"
    :devices="step.devices"
    :given="step.given"
    :working="working"
    :problem="problem"
    @make="sync.makeUpdate"
    @copy="sync.copyCode"
    @done="sync.leave"
  />
  <StopSync
    v-else-if="step?.type === 'stop'"
    :first="step.how"
    :vault="step.name"
    :storage="step.storage"
    :not-backed-up="!isBackedUp"
    :old="vaults.sync(step.number).value?.old && whereText(vaults.sync(step.number).value!.old!)"
    :working="working"
    :problem="problem"
    @stop="sync.stop"
    @cancel="sync.leave"
  />
  <GoingEntries
    v-else-if="step?.type === 'going'"
    :key="step.going.length"
    :vault="step.name"
    :going="step.going"
    :too-large="step.tooLarge"
    :working="working"
    :problem="problem?.text"
    @answer="sync.answerGoing"
    @later="sync.leave"
  />
  <ConfirmAccess
    v-else-if="step?.type === 'access'"
    :key="step.what"
    :vault="step.name"
    :what="step.what"
    :no-kit="!kit"
    :kit-id="kit?.id"
    :strict="kit?.kind === 'strict'"
    :working="working"
    :problem="problem?.text"
    :problem-title="problem?.title"
    @confirm="sync.confirmAccess"
    @seen="sync.confirmAccess(null)"
    @another="sync.another"
    @later="sync.leave"
  />
</template>
