<script setup lang="ts">
import type { EntryType } from '@y3p/core'
import type { VaultView } from '../model'
import { t } from '@local/locales'
import { vaultName } from '../lock/texts'
import { Button, Notice } from '../parts'

/** The first step, when a vault has no entry of this kind. For the slot `empty` of the list. */
defineProps<{
  kind: EntryType
  vault: VaultView
  /** In the full page, which can import */
  inPage?: boolean
}>()
defineEmits<{ scan: [], add: [], import: [] }>()
</script>

<template>
  <Notice class="mx-2 mt-2" :title="t('popup.empty', { kind, vault: vaultName(vault) })">
    <template v-if="vault.readOnly">
      {{ t('popup.emptyReadOnly') }}
    </template>
    <template v-else-if="kind !== 'code'">
      {{ t('popup.emptyOthers') }}
    </template>
    <template v-else-if="inPage">
      {{ t('popup.emptyInPage') }}
    </template>
    <template v-else>
      {{ t('popup.emptyCodes') }}
    </template>
    <template v-if="!vault.readOnly" #actions>
      <Button v-if="kind === 'code' && !inPage" @click="$emit('scan')">
        {{ t('popup.scanThisPage') }}
      </Button>
      <Button :kind="kind === 'code' && !inPage ? 'quiet' : 'main'" @click="$emit('add')">
        {{ t('entry.add', { kind }) }}
      </Button>
      <Button v-if="kind === 'code' && inPage" kind="quiet" @click="$emit('import')">
        {{ t('popup.importCodes') }}
      </Button>
    </template>
  </Notice>
</template>
