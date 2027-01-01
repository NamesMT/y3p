<script setup lang="ts">
import type { EntryView } from '../model'
import { t } from '@local/locales'
import { address, entryName } from '../entry/texts'
import { Button } from '../parts'

/** A login that was typed on the page: as a new entry, or in place of the password of one that is here. */
defineProps<{
  website: string
  account: string | null
  /** What to do with it. `unlock`: all vaults are locked. `known`: it is saved already. */
  state: 'unlock' | 'known' | 'choose'
  /** Those that it can be a new password of. `vault`: the name, if several are open. */
  entries?: readonly { entry: EntryView, number: number, vault: string | null }[]
  /** Nothing can be added to the current vault. */
  readOnly?: boolean
}>()
defineEmits<{ update: [number: number, id: string], add: [], dismiss: [] }>()
</script>

<template>
  <section :aria-label="t('popup.loginTitle')" class="grid grid-cols-1 gap-2 border-b px-edge py-3 wrap-anywhere">
    <div>
      <h2 class="font-650">
        {{ state === 'known' ? t('popup.loginKnown') : t('popup.loginTitle') }}
      </h2>
      <p class="text-small text-muted-foreground">
        <bdi>{{ address(website) }}</bdi><template v-if="account">
          · <bdi>{{ account }}</bdi>
        </template>
      </p>
    </div>
    <p v-if="state === 'unlock'">
      {{ t('popup.loginUnlock') }}
    </p>
    <template v-else>
      <template v-if="state === 'choose'">
        <Button v-for="{ entry, number, vault } in entries" :key="`${number} ${entry.id}`" class="justify-self-start" @click="$emit('update', number, entry.id)">
          {{ t('popup.loginUpdate', { name: [entryName(entry), entry.account, vault].filter(Boolean).join(' · ') }) }}
        </Button>
      </template>
      <div class="flex flex-wrap gap-2.5">
        <Button v-if="state === 'choose' && !readOnly" :kind="entries?.length ? 'quiet' : 'main'" @click="$emit('add')">
          {{ entries?.length ? t('popup.loginNew') : t('common.save') }}
        </Button>
        <Button kind="quiet" @click="$emit('dismiss')">
          {{ state === 'known' ? t('popup.ok') : t('common.notNow') }}
        </Button>
      </div>
    </template>
  </section>
</template>
