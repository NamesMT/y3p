<script setup lang="ts">
import type { WaitingCall } from '@local/app/site-passkeys/types'
import type { SiteChannel } from '@local/app/site-passkeys/useSiteCall'
import type { Vaults } from '@local/app/vault/client'
import Locked from '@local/app/Locked.vue'
import SiteRequest from '@local/app/site-passkeys/SiteRequest.vue'
import { useLocked } from '@local/app/useLocked'
import { PageParts } from '@local/ui'
import { openFullPage } from '../open'
import { answer, holdWindow, isWaiting } from './waiting'

/** The window for one request of a website. Only the click in it lets the website have anything. */
const { vaults } = defineProps<{ vaults: Vaults, waiting: WaitingCall }>()

const locked = useLocked(vaults)
const channel: SiteChannel = {
  answer,
  isWaiting,
  hold: ({ id }, isHeld) => holdWindow(id, isHeld),
  close: () => close(),
}
</script>

<template>
  <PageParts>
    <SiteRequest :vaults="vaults" :locked="locked" :waiting="waiting" :channel="channel" @recover="number => openFullPage(`recover=${number}`)" />
    <Locked :locked="locked" />
  </PageParts>
</template>
