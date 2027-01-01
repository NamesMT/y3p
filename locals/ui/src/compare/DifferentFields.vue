<script setup lang="ts">
import type { DifferenceView, DifferentFieldView, Shown } from '../model'
import type { CopyKind } from './texts'
import { t } from '@local/locales'
import { computed } from 'vue'
import ColourName from '../entry/ColourName.vue'
import EntryTile from '../entry/EntryTile.vue'
import { dateText } from '../lib/texts'
import { Button, RadioCard, RadioCards } from '../parts'
import ShownValue from './ShownValue.vue'
import { copyName, fieldTitle, isSecret, nameOf, valueOf } from './texts'

/** The fields of one entry that differ, each with both values. `back` has the keys of those that come back. */
const { vault, kind, difference, find } = defineProps<{
  vault: string
  kind: CopyKind
  difference: DifferenceView
  /** A secret that is on the screen now */
  find: (key: string, side: 'there' | 'here') => Shown | undefined
}>()
defineEmits<{
  show: [key: string, side: 'there' | 'here']
  hide: [key: string, side: 'there' | 'here']
}>()
const back = defineModel<string[]>('back', { required: true })

const sides = computed(() => [
  {
    side: 'here',
    label: t('compare.keep'),
  },
  {
    side: 'there',
    label: t('common.bringBack'),
  },
] as const)

const isAll = computed(() => back.value.length === difference.fields.length)
/** Of these, more than one value comes back. */
const repeated = computed(() => {
  const chosen = difference.fields.filter(({ key }) => back.value.includes(key))
  return chosen.some(({ field }, i) => isSecret({ field }) && chosen.findIndex(other => other.field === field) !== i)
})

function from(field: DifferentFieldView, side: 'there' | 'here'): string {
  const at = side === 'there'
    ? field.thereAt
    : field.hereAt
  return [
    side === 'there'
      ? copyName(kind)
      : vault,
    at !== null && dateText(at),
    side === 'there' && field.inHistory && t('compare.alsoEarlier'),
  ].filter(Boolean).join(' · ')
}

function entryOf(side: 'there' | 'here') {
  return side === 'there'
    ? difference.there
    : difference.now
}

/** Nobody can get it back afterwards. */
function isLost(field: DifferentFieldView): boolean {
  return back.value.includes(field.key) && !isSecret(field) && valueOf(difference.now, field) !== null
}

function choose(key: string, side: 'there' | 'here' | undefined) {
  const others = back.value.filter(other => other !== key)
  back.value = side === 'there'
    ? [...others, key]
    : others
}
</script>

<template>
  <div class="grid gap-3.5">
    <Button
      v-if="difference.fields.length > 1"
      kind="link"
      class="justify-self-start -my-1.5"
      @click="back = isAll ? [] : difference.fields.map(({ key }) => key)"
    >
      {{ isAll ? t('compare.keepAll') : t('compare.bringAll', { number: difference.fields.length }) }}
    </Button>
    <div v-for="field in difference.fields" :key="field.key">
      <component :is="difference.fields.length > 1 ? 'h3' : 'p'" v-if="difference.fields.length > 1 || difference.here !== 'live'" class="mb-1.5 font-semibold">
        {{ fieldTitle(field) }}
      </component>
      <RadioCards
        :model-value="back.includes(field.key) ? 'there' : 'here'"
        :label="`${nameOf(difference.now ?? difference.there)} · ${fieldTitle(field)}`"
        class="grid gap-x-4 gap-y-1.75 sm:grid-cols-2"
        @update:model-value="side => choose(field.key, side)"
      >
        <RadioCard v-for="{ side, label } in sides" :key="side" :value="side" :label="label" :hint="from(field, side)">
          <!-- Nobody ever sees the key itself. -->
          <bdi v-if="field.field === 'sitePasskey'" class="wrap-anywhere">{{ entryOf(side)?.sitePasskey?.userName }}</bdi>
          <span v-else-if="field.field === 'usedRecoveryCodes'">{{ t(side === 'there' ? 'compare.moreUsed' : 'compare.asMarked') }}</span>
          <ShownValue
            v-else-if="isSecret(field)"
            :name="`${fieldTitle(field)}, ${from(field, side)}`"
            :shown="find(field.key, side)"
            :locked="entryOf(side)?.locked"
            @show="$emit('show', field.key, side)"
            @hide="$emit('hide', field.key, side)"
          />
          <ColourName v-else-if="field.field === 'hue' && entryOf(side)" :hue="entryOf(side)!.hue" />
          <span v-else-if="field.field === 'icon' && entryOf(side)" class="flex items-center gap-2">
            <EntryTile :entry="entryOf(side)!" />
            {{ valueOf(entryOf(side), field) ?? t('field.firstLetter') }}
          </span>
          <span v-else-if="valueOf(entryOf(side), field) === null" class="text-muted-foreground">{{ t('compare.none') }}</span>
          <span v-else class="wrap-anywhere">{{ valueOf(entryOf(side), field) }}</span>
        </RadioCard>
      </RadioCards>
      <p v-if="isLost(field)" class="mt-1.25 text-small text-warning font-semibold">
        {{ t('compare.lost') }}
      </p>
    </div>
    <p v-if="repeated" class="text-small text-muted-foreground">
      {{ t('compare.several') }}
    </p>
  </div>
</template>
