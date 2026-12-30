<script setup lang="ts">
import type { DeviceView, RemovedDevicesView, StorageType } from '../model'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { useNow } from '../lib/clock'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { dateText, listText } from '../lib/texts'
import { Button, Checkbox, Notice, RadioCard, RadioCards } from '../parts'
import { cloudOf } from './clouds'
import { addedThrough, deviceNameOf, perhapsThrough } from './devices'
import { ago } from './texts'

/** Who has the vault. Removing asks what became of the device, because that decides what helps. */
const { devices, storage, old = null } = defineProps<{
  vault: string
  storage: StorageType
  /** The place before, if it is still read. */
  old?: StorageType | null
  /** `null` while the storage is asked */
  devices: DeviceView[] | null
  working?: boolean
  problem?: { title: string, text: string } | null
  /** What the last removal came to */
  removed?: RemovedDevicesView | null
}>()
const emit = defineEmits<{
  remove: [ids: string[]]
  /** Takes over what the devices of the last removal saved since. */
  trust: []
  add: []
  again: []
  done: []
}>()
const cloud = computed(() => cloudOf(storage))
const oldCloud = computed(() => old && cloudOf(old))
const now = useNow()
const MONTH = 30 * 24 * 3_600_000
const nameOf = (id: string) => deviceNameOf(devices ?? [], id)

const chosen = ref<string | null>(null)
const became = ref<'here' | 'lost'>()
const others = ref<string[]>([])
const isMissing = ref(false)
const added = computed(() => chosen.value === null
  ? []
  : addedThrough(devices ?? [], chosen.value))
/** Only a thief hides behind others. */
const perhaps = computed(() => chosen.value === null || became.value !== 'lost'
  ? []
  : perhapsThrough(devices ?? [], chosen.value))
const form = useTemplateRef('form')

function choose(id: string) {
  chosen.value = id
  became.value = undefined
  isMissing.value = false
  // A stolen device can have added others. If the vault knew who added one, it is probably one of the user.
  others.value = [
    ...addedThrough(devices ?? [], id),
    ...perhapsThrough(devices ?? [], id, ['unknown']),
  ].map(({ id }) => id)
}
async function remove() {
  isMissing.value = !became.value
  if (isMissing.value) {
    await nextTick()
    form.value?.querySelector<HTMLElement>('[role=radio]')?.focus()
    return
  }
  const id = chosen.value!
  const also = [
    ...added.value,
    ...perhaps.value,
  ].map(({ id }) => id).filter(id => others.value.includes(id))
  chosen.value = null
  emit('remove', [id, ...also])
}
function also(id: string, isChosen: boolean) {
  others.value = isChosen
    ? [...others.value, id]
    : others.value.filter(other => other !== id)
}

function seenText(at: number): string {
  if (storage !== 'server')
    return t('sync.savedAgo', ago(at, now.value))
  // The server says it only by the hour.
  return now.value - at < 2 * 3_600_000
    ? t('sync.seenLately')
    : t('sync.seenAgo', ago(at, now.value))
}

function addedText(at: number, by: string | null): string {
  const date = dateText(at)
  return by && devices?.some(({ id }) => id === by)
    ? t('sync.addedBy', {
        date,
        name: nameOf(by),
      })
    : t('sync.added', { date })
}

function line({ id, addedAt, seenAt, addedBy }: DeviceView): string {
  return [
    addedAt !== null && addedText(addedAt, addedBy),
    seenAt !== null && seenText(seenAt),
    // As in the log of a server with `--log-ids`
    t('sync.deviceId', {
      id: id.slice(0, 4),
    }),
  ].filter(Boolean).join(' · ')
}
</script>

<template>
  <Sheet v-if="chosen !== null" :key="chosen" :title="t('sync.removeTitle', { name: nameOf(chosen) })" :context="t('sync.contextDevices', { vault })">
    <p>
      {{ t('sync.removeAbout', { vault }) }}
    </p>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="remove">
      <RadioCards v-model="became" :label="t('sync.whereIsIt')" class="grid gap-2.5">
        <RadioCard value="here" :label="t('sync.stillHave')" :hint="t('sync.stillHaveHint')" />
        <RadioCard value="lost" :label="t('sync.isLost')" :hint="t('sync.isLostHint')" />
      </RadioCards>
      <p v-if="isMissing" role="alert" class="text-small text-warning font-650">
        {{ t('sync.chooseOne') }}
      </p>
      <Notice v-if="became === 'lost'" warning :title="t('sync.notEnoughTitle')">
        {{ t('sync.notEnough', { vault }) }}
      </Notice>
      <Notice v-if="storage === 's3'" warning :title="t('sync.noLockOutTitle')">
        {{ t('sync.noLockOut') }}
      </Notice>
      <Notice v-if="cloud" warning :title="t('sync.cloudNoLockOutTitle', { owner: cloud.owner })">
        {{ t('sync.cloudNoLockOut', { owner: cloud.owner }) }}
      </Notice>
      <Notice v-if="old === 's3'" warning :title="t('sync.oldAccessTitle')">
        {{ t('sync.oldKey', { vault }) }}
      </Notice>
      <Notice v-if="oldCloud" warning :title="t('sync.oldAccessTitle')">
        {{ t('sync.oldLogin', { vault, owner: oldCloud.owner }) }}
      </Notice>
      <fieldset v-if="added.length" class="grid gap-2">
        <legend class="mb-2 font-650">
          {{ t('sync.alsoRemove') }}
        </legend>
        <Checkbox v-for="{ id } in added" :key="id" :model-value="others.includes(id)" :label="nameOf(id)" @update:model-value="value => also(id, value === true)" />
      </fieldset>
      <fieldset v-if="perhaps.length" class="grid gap-2">
        <legend class="mb-2 font-650">
          {{ t('sync.alsoOthers') }}
        </legend>
        <p class="text-small text-muted-foreground">
          {{ t('sync.alsoOthersAbout', { name: nameOf(chosen) }) }}
        </p>
        <Checkbox v-for="{ id } in perhaps" :key="id" :model-value="others.includes(id)" :label="nameOf(id)" @update:model-value="value => also(id, value === true)" />
      </fieldset>
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" kind="danger">
          {{ t('common.remove') }}
        </Button>
        <Button kind="quiet" @click="chosen = null">
          {{ t('common.cancel') }}
        </Button>
      </div>
    </form>
  </Sheet>
  <Sheet v-else :title="t('sync.devices')" :context="t('sync.context', { vault })">
    <Notice v-if="removed" :warning="!!removed.changed.length || !!removed.unread.length" :title="t('sync.wasRemoved', { number: removed.names.length, names: listText(removed.names) })">
      <template v-if="removed.changed.length">
        {{ t('sync.wasChanged', { vault }) }}
      </template>
      <template v-else-if="removed.unread.length">
        {{ t('sync.wasUnread') }}
      </template>
      <template v-else>
        {{ t('sync.wasFine', { vault }) }}
      </template>
      <template v-if="removed.changed.length" #actions>
        <Button kind="quiet" :loading="working" @click="$emit('trust')">
          {{ t('sync.takeOver') }}
        </Button>
      </template>
    </Notice>
    <Problem :title="problem?.title ?? ''" :text="problem?.text" />
    <p v-if="!devices && !problem" role="status">
      {{ t('sync.asking', { storage }) }}
    </p>
    <ul v-if="devices" :aria-label="t('sync.devices')">
      <li v-for="device in devices" :key="device.id" class="flex flex-wrap items-center justify-between gap-3 border-b py-3">
        <div class="min-w-35 flex-1 wrap-anywhere">
          <p class="font-650">
            {{ device.isThis ? t('sync.isThis', { name: nameOf(device.id) }) : nameOf(device.id) }}
          </p>
          <p class="text-small text-muted-foreground">
            {{ line(device) }}
          </p>
          <p v-if="device.name === null" class="text-small text-warning font-650">
            {{ t('sync.notInVault', { vault }) }}
          </p>
          <p v-else-if="device.isRemoved" class="text-small text-warning font-650">
            {{ t('sync.removedHasAccess') }}
          </p>
          <p v-else-if="device.lostAdder === 'unknown'" class="text-small text-warning font-650">
            {{ t('sync.unknownAdder', { vault }) }}
          </p>
          <p v-else-if="device.old?.password || device.old?.kit" class="text-small text-warning font-650">
            {{ t('sync.opensWithOld', { what: device.old.password ? 'password' : 'kit' }) }}
          </p>
          <p v-else-if="!device.isThis && device.seenAt !== null && now - device.seenAt > MONTH" class="text-small text-warning font-650">
            {{ t('sync.notHeard') }}
          </p>
        </div>
        <Button v-if="!device.isThis" kind="quiet" :disabled="working" :aria-label="t('sync.removeOne', { name: nameOf(device.id) })" @click="choose(device.id)">
          {{ t('common.remove') }}
        </Button>
      </li>
    </ul>
    <template #actions>
      <Button v-if="problem" @click="$emit('again')">
        {{ t('common.tryAgain') }}
      </Button>
      <Button v-else-if="devices" :disabled="working" @click="$emit('add')">
        {{ t('sync.add') }}
      </Button>
      <Button kind="quiet" :disabled="working && !!devices" data-back @click="$emit('done')">
        {{ t('common.done') }}
      </Button>
    </template>
  </Sheet>
</template>
