<script setup lang="ts">
import type { PasskeyWebsite } from './website'
import { t } from '@local/locales'
import { onMounted, useTemplateRef } from 'vue'
import T from '../lib/T.vue'
import { Button } from '../parts'
import RelatedDomain from './RelatedDomain.vue'
import { useSafeWindow } from './safe'
import SiteName from './SiteName.vue'

defineProps<{
  website: PasskeyWebsite
  topWebsite?: PasskeyWebsite | null
  title: string
  working?: boolean
  back?: 'done' | 'close'
}>()
defineEmits<{ back: [], browser: [] }>()
useSafeWindow()
const heading = useTemplateRef('heading')
onMounted(() => heading.value?.focus())
</script>

<template>
  <main class="min-h-dvh flex px-5.5 py-5" @keydown.esc="!working && !$event.defaultPrevented && $emit('back')">
    <div class="m-auto max-w-105 w-full flex flex-col gap-4 wrap-anywhere look-compact:gap-3">
      <header>
        <h1 ref="heading" tabindex="-1" class="text-title font-650 leading-tight focus-visible:(shadow-none outline-none)">
          <span class="mb-1.5 block"><SiteName :website="website" /></span>
          {{ title }}
        </h1>
        <RelatedDomain :website="website" />
        <p v-if="topWebsite" class="mt-2">
          <T k="sitePasskeys.inFrame" :v="{ topWebsite: typeof topWebsite === 'string' ? topWebsite : topWebsite.host }">
            <template #site>
              <SiteName :website="topWebsite" />
            </template>
          </T>
        </p>
        <slot name="intro" />
      </header>
      <slot />
      <div class="flex flex-col gap-2">
        <slot name="action" />
        <Button v-if="back !== 'close'" kind="quiet" :disabled="working" @click="$emit('browser')">
          {{ t('sitePasskeys.useBrowser') }}
        </Button>
        <Button :kind="back === 'close' ? 'main' : 'link'" :disabled="working" data-back @click="$emit('back')">
          {{ back === 'done' ? t('common.done') : back === 'close' ? t('common.close') : t('common.cancel') }}
        </Button>
      </div>
    </div>
  </main>
</template>
