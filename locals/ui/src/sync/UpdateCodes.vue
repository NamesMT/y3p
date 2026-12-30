<script setup lang="ts">
import type { FollowerView, PairingView, StorageType } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button } from '../parts'
import CodeSteps from './CodeSteps.vue'
import { useTimeLeft } from './values'

/** Brings the other devices to where the vault is now. A y3p server needs one code for each of them. */
const { devices, given, storage } = defineProps<{
  vault: string
  storage: StorageType
  /** It has just moved, or got a new key. */
  isDone?: boolean
  devices: FollowerView[]
  /** `device`: for whom it is. `null` for all. */
  given: PairingView & { device: string | null } | null
  working?: boolean
  problem?: { title: string, text: string } | null
}>()
defineEmits<{ make: [device: string | null], copy: [], done: [] }>()

const { left, isOver } = useTimeLeft(() => given?.ends)
const nameOf = ({ name }: FollowerView) => name || t('syncSetup.unnamedDevice')
const name = computed(() => {
  const device = devices.find(({ id }) => id === given?.device)
  return device
    ? nameOf(device)
    : null
})
</script>

<template>
  <Sheet :title="name ? t('syncSetup.updateFor', { name }) : t('syncSetup.bringOthers')" :context="t('sync.context', { vault })">
    <p v-if="isDone && !given" role="status">
      {{ t('syncSetup.moveDone', { vault }) }}
    </p>
    <p v-if="!devices.length">
      {{ t('syncSetup.noOthers') }}
    </p>
    <template v-else-if="given && isOver">
      <p>{{ name ? t('syncSetup.updateOverFor', { name }) : t('syncSetup.updateOver') }}</p>
    </template>
    <CodeSteps
      v-else-if="given"
      :given="given"
      kind="update"
      :vault="vault"
      :storage="storage"
      :left="left"
      @copy="$emit('copy')"
    />
    <template v-else>
      <p v-if="storage === 'server'">
        {{ t('syncSetup.eachCode') }}
      </p>
      <p v-else>
        {{ t('syncSetup.oneCode') }}
      </p>
      <ul :aria-label="t('sync.devices')">
        <li v-for="device in devices" :key="device.id" class="flex flex-wrap items-center justify-between gap-3 border-b py-3">
          <div class="min-w-35 flex-1 wrap-anywhere">
            <p class="font-650">
              {{ nameOf(device) }}
            </p>
            <p v-if="device.isWaiting" class="text-small text-muted-foreground">
              {{ t('syncSetup.notHere') }}
            </p>
          </div>
          <Button v-if="storage === 'server'" kind="quiet" :disabled="working" :aria-label="t('syncSetup.makeCodeFor', { name: nameOf(device) })" @click="$emit('make', device.id)">
            {{ t('syncSetup.makeCode') }}
          </Button>
        </li>
      </ul>
    </template>
    <Problem :title="problem?.title ?? ''" :text="problem?.text" />
    <template #actions>
      <Button v-if="given && isOver" :loading="working" @click="$emit('make', given.device)">
        {{ t('syncSetup.newCode') }}
      </Button>
      <Button v-else-if="!given && storage !== 'server' && devices.length" :loading="working" @click="$emit('make', null)">
        {{ t('syncSetup.makeCode') }}
      </Button>
      <Button :kind="!devices.length || (given && !isOver) ? 'main' : 'quiet'" :disabled="working" data-back @click="$emit('done')">
        {{ t('common.done') }}
      </Button>
    </template>
  </Sheet>
</template>
