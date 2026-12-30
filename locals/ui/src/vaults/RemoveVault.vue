<script setup lang="ts">
import type { LastBackupView } from '../model'
import { t } from '@local/locales'
import { computed, ref, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { dateText, momentText } from '../lib/texts'
import { Button, Field, Input, Notice } from '../parts'
import { backupDoubt, isTyped } from './texts'

/** Also for a locked vault, whose password may be forgotten. */
const { vault, lastBackup, working = false } = defineProps<{
  /** As the user sees it now: the name, or "Vault 02" while it is locked */
  vault: string
  /** `null` if nobody knows */
  changedAt: number | null
  /** `null` if it was never exported */
  lastBackup: LastBackupView | null
  working?: boolean
  problem?: string
}>()
const emit = defineEmits<{ remove: [], cancel: [] }>()

const doubt = computed(() => backupDoubt(lastBackup))

const typed = ref('')
const isWrong = ref(false)
watch(typed, () => isWrong.value = false)

const form = useTemplateRef('form')
function remove() {
  if (working)
    return
  isWrong.value = !isTyped(typed.value, vault)
  if (isWrong.value)
    form.value?.querySelector('input')?.focus()
  else
    emit('remove')
}
</script>

<template>
  <Sheet :title="t('vaults.removeTitle', { vault })" :context="t('vaults.manage')">
    <p>{{ t('vaults.removeAbout', { vault }) }}</p>
    <dl class="border-t">
      <div class="flex flex-wrap justify-between gap-x-3 border-b py-2.5">
        <dt class="font-650">
          {{ t('vaults.lastChange') }}
        </dt>
        <dd>{{ changedAt === null ? t('vaults.notKnown') : momentText(changedAt) }}</dd>
      </div>
      <div class="flex flex-wrap justify-between gap-x-3 border-b py-2.5">
        <dt class="font-650">
          {{ t('vaults.lastBackup') }}
        </dt>
        <dd>{{ lastBackup ? dateText(lastBackup.at) : t('vaults.never') }}</dd>
      </div>
    </dl>
    <Notice v-if="doubt" warning :title="doubt.title">
      {{ doubt.text }}
    </Notice>
    <form ref="form" class="grid gap-4" novalidate @submit.prevent="remove">
      <Field :label="t('vaults.typeName', { vault })" :error="isWrong ? t('vaults.typeExactly', { vault }) : undefined">
        <Input v-model="typed" />
      </Field>
      <Problem :title="t('vaults.notRemoved')" :text="problem" />
      <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
        <Button type="submit" kind="danger" :loading="working">
          {{ t('vaults.move') }}
        </Button>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
          {{ t('vaults.keep') }}
        </Button>
      </div>
    </form>
  </Sheet>
</template>
