<script setup lang="ts">
import type { KeysChanged } from '@local/ui'
import type { Keys } from '../useKeys'
import type { Sync } from '../useSync'
import { t } from '@local/locales'
import { AddPasskey, AskPassword, ChangeKit, ChangePassword, CheckKit, ChooseKit, CopyToNewVault, CreateVault, FreshKeys, FreshList, OpenAsSeparate, RemovedVaults, RemoveVault, ShowKit, SkipKit } from '@local/ui'
import { computed } from 'vue'
import { platform } from '../platform'

/** The page of `keys.step`. */
const { keys, sync } = defineProps<{ keys: Keys, sync: Sync }>()
/** An entry of the vault that is shown */
defineEmits<{ entry: [id: string] }>()
const { step, working, problem, oldCopyLeft, copied, fresh, round } = keys

function endOld() {
  keys.fromGuide((_, old) => sync.startStop(old, 'delete'))
}
/** On S3, a new key does it, and on our server the end of its access. */
function lockOut() {
  const isKey = fresh.value?.old?.storage === 's3'
  keys.fromGuide((_, old) => isKey
    ? sync.startMove(old)
    : void sync.showDevices(old))
}

const vault = computed(() => {
  const now = step.value
  return now && 'name' in now
    ? now.name
    : ''
})
const kitChange = computed((): KeysChanged | null => step.value?.type === 'changeKit' && step.value.result
  ? { ...step.value.result, oldCopyLeft: oldCopyLeft.value }
  : null)
</script>

<template>
  <CreateVault
    v-if="step?.type === 'create'"
    :key="`${step.kind} ${round}`"
    :kind="step.kind"
    :name="{ first: t('start.personal'), passwords: t('start.passwords'), other: '' }[step.kind]"
    :device="step.device"
    :working="working"
    :problem="problem"
    @create="keys.create"
    @back="keys.leave"
  />

  <AskPassword
    v-else-if="step?.type === 'ask'"
    :vault="vault"
    :can-copy="step.next !== 'passkey'"
    :working="working"
    :problem="problem"
    @check="keys.checkOwner"
    @new-vault="keys.startCopy(step.number)"
    @cancel="keys.endAsking"
  />
  <ChooseKit v-else-if="step?.type === 'chooseKit'" :vault="vault" :first-run="step.isFirst" :can-cancel="!step.isFirst && !step.old" :working="working" :problem="problem" @make="keys.makeKit" @skip="keys.toStep('skipKit')" @cancel="keys.endKitChange" />
  <ShowKit v-else-if="step?.type === 'showKit'" :vault="vault" :kit="step.kit!" @saved="keys.toStep('checkKit')" @skip="keys.toStep('skipKit')" />
  <CheckKit
    v-else-if="step?.type === 'checkKit'"
    :vault="vault"
    :kit="step.kit!"
    :first-run="step.isFirst"
    :working="working"
    :problem="problem"
    @checked="keys.confirmKit"
    @back="keys.toStep('showKit')"
  />
  <SkipKit
    v-else-if="step?.type === 'skipKit'"
    :vault="vault"
    :old-kit="step.kit ? step.old?.id : undefined"
    :old-is-strict="step.old?.kind === 'strict'"
    @back="keys.toStep(step.kit ? 'showKit' : 'chooseKit')"
    @skip="keys.skipKit"
  />
  <ChangeKit
    v-else-if="step?.type === 'changeKit'"
    :vault="vault"
    :kit="step.kit"
    :working="working"
    :problem="problem"
    :result="kitChange"
    :is-saved="step.isSaved"
    @make="keys.makeKit"
    @new-vault="keys.startCopy(step.number)"
    @export="keys.exportNow"
    @again="keys.changeOldCopy"
    @done="keys.endKitChange"
    @cancel="keys.endKitChange"
  />

  <ChangePassword
    v-else-if="step?.type === 'password'"
    :vault="vault"
    :kit="step.kit"
    :working="working"
    :problem="problem"
    :result="step.result && { ...step.result, oldCopyLeft }"
    @change="keys.changePassword"
    @new-vault="keys.startCopy(step.number)"
    @export="keys.exportNow"
    @again="keys.changeOldCopy"
    @done="keys.leave"
    @cancel="keys.leave"
  />

  <AddPasskey v-else-if="step?.type === 'passkey'" :vault="vault" :working="working" :saving="step.isSaving" :problem="problem" @add="keys.turnOnPasskey" @cancel="keys.leave" />

  <OpenAsSeparate
    v-else-if="step?.type === 'copy' && step.backup"
    :vault="vault"
    :saved-at="step.backup.at"
    :counts="step.backup.contents.counts"
    :trash="step.backup.contents.trash"
    :is-old-password="step.isOldPassword"
    :working="working"
    :problem="problem"
    :result="copied"
    @create="keys.makeCopy"
    @kit="keys.backUpCopy"
    @done="keys.endCopy"
    @cancel="keys.cancelSeparate"
  />
  <CopyToNewVault
    v-else-if="step?.type === 'copy'"
    :vault="vault"
    :entries="keys.countOf(step.number, false)"
    :trash="keys.countOf(step.number, true)"
    :drafts="step.drafts"
    :is-old-password="step.isOldPassword"
    :working="working"
    :problem="problem"
    :result="copied"
    @create="keys.makeCopy"
    @kit="keys.backUpCopy"
    @done="keys.endCopy"
    @cancel="keys.leave"
  />

  <FreshList
    v-else-if="step?.type === 'fresh' && fresh && step.shows === 'list'"
    :vault="fresh.vault"
    :entries="fresh.entries"
    :working="working"
    :problem="problem"
    @tick="keys.tick"
    @open="id => { keys.leave(); $emit('entry', id) }"
    @visit="platform.openWebsite"
    @back="keys.showFresh('guide')"
  />
  <FreshKeys
    v-else-if="step?.type === 'fresh' && fresh"
    :vault="fresh.vault"
    :old="fresh.old"
    :backup="fresh.backup"
    :sync="fresh.sync"
    :is-elsewhere="fresh.isElsewhere"
    :changed="fresh.changed"
    :left="fresh.left"
    :trash="fresh.trash"
    :refused="fresh.refused"
    :has-unknown="fresh.hasUnknown"
    :working="working"
    :problem="problem"
    @kit="keys.backUpFresh"
    @export="keys.backUpFresh"
    @connect="keys.fromGuide(number => sync.startConnect(number))"
    @add-device="keys.fromGuide(number => sync.addDevice(number))"
    @websites="keys.showFresh('list')"
    @lock-out="lockOut"
    @end-old="endOld"
    @unlock-old="keys.unlockOld"
    @remove="keys.removeOld"
    @hide="keys.hideFresh"
    @close="keys.leave"
  />

  <RemoveVault
    v-else-if="step?.type === 'remove'"
    :vault="keys.nameOf(step.number)"
    :changed-at="step.changedAt"
    :last-backup="step.lastBackup"
    :working="working"
    :problem="problem"
    @remove="keys.remove"
    @cancel="keys.endRemoving"
  />
  <RemovedVaults
    v-else-if="step?.type === 'removed'"
    :vaults="step.vaults"
    :working="working"
    :problem="problem"
    @put-back="number => keys.putBack(number)"
    @compare="number => keys.putBack(number)"
    @delete-for-good="keys.deleteForGood"
    @back="keys.leave"
  />
</template>
