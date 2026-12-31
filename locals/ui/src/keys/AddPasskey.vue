<script setup lang="ts">
import { t } from '@local/locales'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Notice } from '../parts'

/** What it means that a fingerprint or the like unlocks a vault. The browser asks for it in the click on the button. */
defineProps<{
  vault: string
  working?: boolean
  /** The browser has its answer: nobody can cancel any more. */
  saving?: boolean
  /** Why the last try failed. Nothing before each new one. */
  problem?: string
}>()
defineEmits<{ add: [], cancel: [] }>()
</script>

<template>
  <Sheet :title="t('settings.passkey')" :context="vault">
    <p>{{ t('keys.passkeyAbout') }}</p>
    <Notice warning :title="t('keys.passkeyOthers')">
      {{ t('keys.passkeyOthersAbout') }}
    </Notice>
    <p>{{ t('keys.passkeyLocked') }}</p>
    <p>{{ t('keys.passkeyAsks') }}</p>
    <p class="text-small text-muted-foreground">
      {{ t('keys.passkeyCopied') }}
    </p>
    <Problem :title="t('keys.passkeyNot')" :text="problem" />
    <template #actions>
      <Button :loading="working" @click="$emit('add')">
        {{ t('keys.passkeyAdd') }}
      </Button>
      <Button kind="quiet" :disabled="saving" data-back @click="$emit('cancel')">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Sheet>
</template>
