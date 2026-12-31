<script setup lang="ts">
import type { Look } from '../model'
import type { Installation } from '../web/texts'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import Sheet from '../lib/Sheet.vue'
import { speak } from '../lib/speak'
import T from '../lib/T.vue'
import { Button, Notice, RadioCards } from '../parts'
import { safariSteps } from '../web/texts'
import LookCard from './LookCard.vue'

const { mode = 'system', removed = 0, installation } = defineProps<{
  mode?: 'light' | 'dark' | 'system'
  /** How many are in "Removed vaults" */
  removed?: number
  /** Only in a browser, which can have deleted a vault */
  installation?: Installation
}>()
const emit = defineEmits<{ create: [], restore: [], join: [], showRemoved: [], install: [], home: [] }>()
const look = defineModel<Look>('look', { required: true })

const looks = ['calm', 'compact', 'large'] as const
/** Safari keeps the vaults of the installed app apart, and for longer. So that comes before the first vault. */
const steps = computed(() => safariSteps(installation))

/** The browser does not let us ask, so the user looks in its menu. */
const byHand = ref(false)
function install() {
  if (installation === 'prompt')
    return emit('install')
  byHand.value = true
  speak(t('web.installByHand'))
}
</script>

<template>
  <Sheet :title="t('start.welcome')" :context="t('start.onDevice')">
    <p>{{ t('start.about') }}</p>
    <Notice v-if="steps" :title="t('web.installFirst')">
      <T k="web.installFirstAbout" :v="{ steps }" />
      <template #actions>
        <Button kind="quiet" @click="$emit('home')">
          {{ t('web.homePage') }}
        </Button>
      </template>
    </Notice>
    <Notice v-else-if="installation && installation !== 'installed'" :title="t('web.recommend')">
      <p>{{ t('web.recommendAbout') }}</p>
      <p v-if="byHand && installation !== 'prompt'" class="mt-1.5">
        {{ t('web.installByHand') }}
      </p>
      <template #actions>
        <Button kind="quiet" @click="$emit('home')">
          {{ t('web.homePage') }}
        </Button>
        <Button kind="quiet" @click="install">
          {{ t('web.installPwa') }}
        </Button>
      </template>
    </Notice>
    <div>
      <h2 class="mb-2.5 font-650">
        {{ t('start.chooseLook') }}
      </h2>
      <RadioCards v-model="look" :label="t('start.look')" class="flex flex-wrap gap-2.5">
        <LookCard v-for="name in looks" :key="name" :look="name" :mode="mode" />
      </RadioCards>
    </div>
    <slot />
    <Notice v-if="installation" :title="t('web.wasHere')">
      {{ t('web.wasHereAbout') }}
    </Notice>
    <Notice v-else warning :title="t('start.keepCopy')">
      {{ t('start.keepCopyAbout') }}
    </Notice>
    <div v-if="removed" class="flex flex-wrap items-center justify-between gap-3 border-t pt-3">
      <p>{{ t('vaults.stillHere', { number: removed }) }}</p>
      <Button kind="link" @click="$emit('showRemoved')">
        {{ t('vaults.removedTitle') }}
      </Button>
    </div>
    <template #actions>
      <Button :kind="steps ? 'quiet' : 'main'" @click="$emit('create')">
        {{ steps ? t('web.createHere') : t('start.create') }}
      </Button>
      <Button kind="quiet" @click="$emit('restore')">
        {{ t('start.restore') }}
      </Button>
      <Button kind="quiet" @click="$emit('join')">
        {{ t('start.join') }}
      </Button>
    </template>
  </Sheet>
</template>
