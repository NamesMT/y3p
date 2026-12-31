<script setup lang="ts">
import type { EntryView, VaultView } from '../model'
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { computed, ref } from 'vue'
import { entryName } from '../entry/texts'
import Problem from '../lib/Problem.vue'
import { isolated } from '../lib/texts'
import { Button, Checkbox, Field, Input, Select } from '../parts'
import { optionOf } from '../vault/texts'
import SiteWindow from './SiteWindow.vue'
import { websiteParts } from './website'

const { website, companion, vaults } = defineProps<{
  website: PasskeyWebsite
  topWebsite?: PasskeyWebsite | null
  userName: string
  companion?: EntryView | null
  earlier?: boolean
  /** First choice first. */
  vaults: readonly VaultView[]
  working?: boolean
  problem?: string
}>()
defineEmits<{
  create: [choice: { vault: number, name: string, locks: boolean }]
  browser: []
  cancel: []
}>()

const choices = computed(() => vaults.filter(vault => !vault.removed).map(optionOf))
const vault = ref(choices.value.find(option => !option.disabled)?.value)
const name = ref(companion?.name || websiteParts(website).domain)
const lock = ref(true)
const canCreate = computed(() => name.value.trim() && choices.value.some(option => !option.disabled && option.value === vault.value))
</script>

<template>
  <SiteWindow :website="website" :top-website="topWebsite" :title="t('sitePasskeys.createTitle')" :working="working" @back="$emit('cancel')" @browser="$emit('browser')">
    <template #intro>
      <p class="mt-2 text-muted-foreground">
        {{ t(earlier ? 'sitePasskeys.another' : 'sitePasskeys.createText') }}
      </p>
    </template>
    <div class="grid grid-cols-1 gap-3">
      <p><span class="mr-2 text-small text-muted-foreground">{{ t('field.account') }}</span><bdi class="font-650">{{ userName }}</bdi></p>
      <Field :label="t('field.name')" required>
        <Input v-model="name" :disabled="working" />
      </Field>
      <p v-if="choices.length === 1">
        <span class="mr-2 text-small text-muted-foreground">{{ t('vault.label') }}</span><bdi>{{ choices[0]!.label }}</bdi>
      </p>
      <Field v-else :label="t('vault.label')">
        <Select v-model="vault" :options="choices" :disabled="working" />
      </Field>
      <Checkbox v-if="companion?.locked" v-model="lock" :disabled="working" :label="t('sitePasskeys.lockLike', { name: isolated(entryName(companion)) })" />
    </div>
    <Problem :title="t('sitePasskeys.savingFailed')" :text="problem" />
    <template #action>
      <Button :disabled="!canCreate" :loading="working" @click="$emit('create', { vault: Number(vault), name: name.trim(), locks: !!companion?.locked && lock })">
        {{ t('sitePasskeys.create') }}
      </Button>
    </template>
  </SiteWindow>
</template>
