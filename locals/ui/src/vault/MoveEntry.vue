<script setup lang="ts">
import type { EntryView, Problem, VaultView } from '../model'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import { Button, Dialog, Field, Notice, Select } from '../parts'
import { optionOf } from './texts'

/** Moves an entry to another open vault. When it is done, the app closes this. */
const { vaults, from } = defineProps<{
  entry: EntryView
  /** All of them, also those that are locked. */
  vaults: VaultView[]
  /** The number of its vault. */
  from: number
  moving?: boolean
  problem?: Problem | null
}>()
defineEmits<{ move: [to: number] }>()
const open = defineModel<boolean>('open', { required: true })

const others = computed(() => vaults.filter(({ number, removed }) => number !== from && !removed))
const isReady = (vault: VaultView) => vault.open && !vault.readOnly
const options = computed(() => others.value.map(optionOf))
const to = ref<string>()
watch(open, () => {
  const ready = others.value.filter(isReady)
  to.value = ready.length === 1
    ? String(ready[0]!.number)
    : undefined
}, { immediate: true })
</script>

<template>
  <Dialog v-model:open="open" :title="entry.name ? t('page.moveTitle', { name: entry.name }) : t('page.moveTitleUnnamed')">
    <Notice v-if="problem" warning :title="t('page.notMoved')">
      {{ problem.text }}
    </Notice>
    <template v-if="others.some(isReady)">
      <Field id="move-to" :label="t('vault.label')">
        <Select v-model="to" :options="options" />
      </Field>
      <p class="text-muted-foreground">
        {{ t('page.moveAbout') }}
      </p>
    </template>
    <p v-else>
      {{ t('page.moveLocked') }}
    </p>
    <template #actions>
      <Button v-if="others.some(isReady)" :disabled="!to" :loading="moving" @click="$emit('move', Number(to))">
        {{ t('page.move') }}
      </Button>
      <Button kind="quiet" @click="open = false">
        {{ t('common.cancel') }}
      </Button>
    </template>
  </Dialog>
</template>
