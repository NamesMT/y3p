<script setup lang="ts">
import type { PairingView, StorageType } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import T from '../lib/T.vue'
import { Button, Field, Notice, Textarea } from '../parts'
import { cloudOf } from './clouds'

/** A code and its password, for another device. They go two ways, so that one of them alone is of no use. */
const { storage } = defineProps<{
  given: PairingView
  /** A pairing code can be saved as a file too. */
  kind: 'pairing' | 'update'
  vault: string
  storage: StorageType
  /** "9:30", or `null` if the code does not end */
  left: string | null
}>()
defineEmits<{ copy: [], save: [] }>()
const cloud = computed(() => cloudOf(storage))
</script>

<template>
  <ol class="grid gap-4">
    <li>
      <h2 class="font-650">
        {{ t('syncSetup.step1', { kind }) }}
      </h2>
      <p class="mb-2 text-small text-muted-foreground">
        {{ kind === 'pairing' ? t('syncSetup.sendPairing') : t('syncSetup.sendUpdate', { vault }) }}
      </p>
      <Field :label="kind === 'pairing' ? t('syncSetup.pairingCode') : t('syncSetup.updateCode')">
        <Textarea :model-value="given.code" readonly rows="3" />
      </Field>
      <div class="mt-2 flex flex-wrap gap-2.5">
        <Button kind="quiet" @click="$emit('copy')">
          {{ t('syncSetup.copyCode') }}
        </Button>
        <Button v-if="kind === 'pairing'" kind="quiet" @click="$emit('save')">
          {{ t('syncSetup.saveFile') }}
        </Button>
      </div>
    </li>
    <li>
      <h2 class="font-650">
        {{ t('syncSetup.step2', { kind }) }}
      </h2>
      <p class="my-2 text-[calc(var(--text)*1.7)] font-650 font-mono">
        {{ given.password }}
      </p>
      <p class="text-small text-muted-foreground">
        {{ cloud ? t('syncSetup.neverSend') : t('syncSetup.neverSendBoth') }}
      </p>
    </li>
    <slot />
  </ol>
  <p v-if="left !== null">
    <T k="syncSetup.worksFor" :v="{ left }">
      <template #time="{ text }">
        <span class="tabular-nums">{{ text }}</span>
      </template>
    </T>
  </p>
  <Notice v-else-if="storage === 's3'" warning :title="t('syncSetup.noEndTitle')">
    {{ t('syncSetup.noEnd') }}
  </Notice>
  <p v-else-if="cloud">
    {{ t('syncSetup.thenSignsIn', { owner: cloud.owner }) }}
  </p>
</template>
