<script setup lang="ts">
import { t } from '@local/locales'
import { computed, onMounted, useId, useTemplateRef } from 'vue'
import { useNarrow } from '../lib/narrow'
import { Select } from '../parts'

/**
 * The frame of the settings, beside the left column of the full page: the names of all pages, and in the slot
 * the current one, such as `LookSettings`, `ManageVaults` or `BackupState`.
 */
const { vault, fills } = defineProps<{
  /** The one that is shown now, as the user sees it, or `null` without any */
  vault: string | null
  /** Whether this app fills in websites */
  fills: boolean
}>()

type Section = 'look' | 'filling' | 'vaults' | 'unlocking' | 'sync' | 'backup' | 'moving' | 'advanced'
const section = defineModel<Section>('section', { required: true })

const groups = computed<{ title: string, sections: { value: Section, label: string }[] }[]>(() => [
  {
    title: t('settings.thisDevice'),
    sections: [
      {
        value: 'look',
        label: t('settings.look'),
      },
      ...fills
        ? [
            {
              value: 'filling' as const,
              label: t('settings.filling'),
            },
          ]
        : [],
      {
        value: 'vaults',
        label: t('vaults.manage'),
      },
      {
        value: 'advanced',
        label: t('settings.advanced'),
      },
    ],
  },
  ...vault === null
    ? []
    : [
        {
          title: t('settings.ofVault', { vault }),
          sections: [
            {
              value: 'unlocking' as const,
              label: t('settings.unlocking'),
            },
            {
              value: 'sync' as const,
              label: t('settings.sync'),
            },
            {
              value: 'backup' as const,
              label: t('backup.title'),
            },
            {
              value: 'moving' as const,
              label: t('settings.moving'),
            },
          ],
        },
      ],
])
const isNarrow = useNarrow()
const title = computed(() => groups.value.flatMap(({ sections }) => sections).find(({ value }) => value === section.value)?.label)

const id = useId()
const heading = useTemplateRef('heading')
onMounted(() => heading.value?.focus())
</script>

<template>
  <div class="min-h-0 flex flex-1 flex-col md:grid md:grid-cols-[max(164px,10.5rem)_minmax(0,1fr)]">
    <div v-if="isNarrow" class="px-5 pt-4.5 look-compact:(px-3.5 pt-3)">
      <Select v-model="section" :options="groups.flatMap(({ sections }) => sections)" :aria-label="t('settings.title')" class="font-650" />
    </div>
    <nav v-else :aria-label="t('settings.title')" class="flex flex-col gap-y-1 border-r px-2.5 py-3.75">
      <div v-for="({ title: name, sections }, i) in groups" :key="i" class="min-w-0 not-first:mt-3">
        <p :id="`${id}-${i}`" class="mx-2 mb-1 text-small text-muted-foreground wrap-anywhere">
          {{ name }}
        </p>
        <ul :aria-labelledby="`${id}-${i}`" class="flex flex-col gap-0.5">
          <li v-for="{ value, label } in sections" :key="value">
            <button
              type="button"
              :aria-current="value === section ? 'page' : undefined"
              class="min-h-9 w-full cursor-pointer border border-transparent rounded-ctl px-2 py-1 text-left look-compact:min-h-7 wrap-anywhere hover:bg-card aria-[current=page]:(bg-card font-650) focus-visible:-outline-offset-2"
              @click="section = value"
            >
              {{ label }}
            </button>
          </li>
        </ul>
      </div>
    </nav>
    <section :aria-labelledby="`${id}-title`" class="min-h-0 min-w-0 flex flex-col">
      <!-- On a narrow page, the list above says it. -->
      <div :class="!isNarrow && 'border-b px-5 py-3.5 look-compact:(px-3.5 py-2)'">
        <h2 :id="`${id}-title`" ref="heading" tabindex="-1" :class="isNarrow ? 'sr-only' : 'text-[calc(var(--text)+0.25rem)] font-650 leading-tight outline-none focus-visible:shadow-none'">
          {{ title }}
        </h2>
      </div>
      <div class="min-h-0 flex-1 md:overflow-y-auto">
        <div class="grid grid-cols-[minmax(0,1fr)] max-w-155 content-start gap-4 px-5 pb-7 pt-4.5 look-compact:(gap-3 px-3.5 pt-3)">
          <slot />
        </div>
      </div>
    </section>
  </div>
</template>
