<script setup lang="ts">
import type { RecoveryCodeView } from '../model'
import { t } from '@local/locales'
import { computed } from 'vue'
import LockedValue from '../locked/LockedValue.vue'
import { Button, Checkbox } from '../parts'

/** The recovery codes of a website in `EntryDetail`, in a `<dl>`. `codes` are `null` while they are hidden. */
const { codes } = defineProps<{ codes: readonly RecoveryCodeView[] | null, sealed: boolean, readOnly: boolean }>()
defineEmits<{ show: [], hide: [], copy: [text: string], mark: [id: string, used: boolean] }>()

const left = computed(() => codes?.filter(({ used }) => !used).length ?? 0)
</script>

<template>
  <div>
    <dt>{{ t('field.siteRecoveryCodes') }}</dt>
    <dd class="mt-0.5">
      <template v-if="codes">
        <p>{{ codes.length ? t('entry.codesLeft', { left }) : t('field.empty') }}</p>
        <ul v-if="codes.length" class="my-1">
          <li v-for="code in codes" :key="code.id" class="flex flex-wrap items-center gap-x-4 gap-y-1 border-b py-1.5">
            <span data-secret class="min-w-0 flex-1 basis-40 whitespace-pre-wrap wrap-anywhere" :class="code.used ? 'text-muted-foreground line-through' : 'font-650'">{{ code.text }}</span>
            <Checkbox :model-value="code.used" :disabled="readOnly" :label="t('entry.codeUsed')" :spoken="t('entry.codeUsedOf', { code: code.text })" @update:model-value="used => $emit('mark', code.id, used)" />
            <Button kind="link" :aria-label="t('entry.copyOne', { code: code.text })" @click="$emit('copy', code.text)">
              {{ t('common.copy') }}
            </Button>
          </li>
        </ul>
      </template>
      <div class="flex flex-wrap items-center gap-x-2.5">
        <LockedValue v-if="!codes && sealed" />
        <Button kind="link" :aria-label="codes ? t('entry.hideRecoveryCodes') : t('entry.showRecoveryCodes')" @click="codes ? $emit('hide') : $emit('show')">
          {{ codes ? t('common.hide') : t('common.show') }}
        </Button>
      </div>
    </dd>
  </div>
</template>
