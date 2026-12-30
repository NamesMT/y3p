<script setup lang="ts">
import type { DraftView } from '../model'
import { t } from '@local/locales'
import { onMounted, ref } from 'vue'
import { speak } from '../lib/speak'
import { momentText } from '../lib/texts'
import { AlertAction, AlertDialog, Button, Notice } from '../parts'

/** Offers the forms again that a locked vault or a closed page left behind. */
const { drafts } = defineProps<{ drafts: DraftView[] }>()
defineEmits<{ open: [id: string], discard: [id: string] }>()

onMounted(() => speak(t('form.draftsTitle')))

function nameOf({ name, kind, isNew }: DraftView) {
  if (!kind)
    return t('form.draftUnknown')
  if (!name)
    return t(isNew ? 'form.draftNew' : 'form.draftEdited', { kind })
  return t(isNew ? 'form.draftNewOf' : 'form.draftEditedOf', { kind, name })
}

const discarding = ref<DraftView>()
const asks = ref(false)
function ask(draft: DraftView) {
  discarding.value = draft
  asks.value = true
}
</script>

<template>
  <Notice :title="t('form.draftsTitle')" class="m-2.5">
    <ul class="grid gap-2">
      <li v-for="draft in drafts" :key="draft.id" class="flex flex-wrap items-center gap-x-4 gap-y-1">
        <div class="min-w-0 flex-1 basis-45">
          <b class="text-foreground font-semibold">{{ nameOf(draft) }}</b>
          <p class="text-small">
            {{ draft.opens ? draft.at === null ? '' : momentText(draft.at) : t('form.draftDamaged') }}
          </p>
        </div>
        <div class="flex flex-wrap gap-2.5">
          <Button v-if="draft.opens" kind="quiet" class="text-foreground" :aria-label="t('form.goOnWith', { draft: nameOf(draft) })" @click="$emit('open', draft.id)">
            {{ t('common.goOn') }}
          </Button>
          <Button kind="danger" :aria-label="t('form.discardOf', { draft: nameOf(draft) })" @click="ask(draft)">
            {{ t('form.discard') }}
          </Button>
        </div>
      </li>
    </ul>
    <AlertDialog
      v-model:open="asks"
      :title="t('form.discardTitle')"
      :description="discarding?.kind === 'password' ? t('form.discardPassword') : t('form.noUndo')"
      :cancel="t('common.keepThem')"
    >
      <template #actions>
        <AlertAction kind="danger" @click="$emit('discard', discarding!.id)">
          {{ t('form.discard') }}
        </AlertAction>
      </template>
    </AlertDialog>
  </Notice>
</template>
