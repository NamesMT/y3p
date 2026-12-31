<script setup lang="ts">
import type { DifferenceView, Shown } from '../model'
import type { Choice, Pick } from './choice'
import type { CompareProblem, CopyKind } from './texts'
import { t } from '@local/locales'
import { computed, ref, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { dateText } from '../lib/texts'
import LockMark from '../locked/LockMark.vue'
import { Button, Checkbox, Notice } from '../parts'
import { changeCount, crowded, picksOf } from './choice'
import DifferentFields from './DifferentFields.vue'
import { compareProblemText, copyName, fieldTitle, nameOf, returnText } from './texts'

/** One secret of one of the two copies */
export interface SecretPlace {
  id: string
  key: string
  side: 'there' | 'here'
}

/** What another copy of the vault has, entry by entry. At first everything stays as it is. */
const { vault, copy, differences, shown = [], working = false, problem = null } = defineProps<{
  vault: string
  copy: {
    kind: CopyKind
    /** `null` if nobody knows when it was saved */
    at: number | null
    /** Only a later version of y3p understands all of it. */
    needsNewerVersion: boolean
    /** It can have something that is not in `differences`. */
    hasUnknown: boolean
  }
  /** With another list, all choices start again. */
  differences: DifferenceView[]
  /** The secrets on the screen. Of a one-time code, the key and its settings as text. */
  shown?: (SecretPlace & { value: Shown })[]
  working?: boolean
  /** Of the last try. `null` before each new one. */
  problem?: CompareProblem | null
}>()
const emit = defineEmits<{
  show: [secret: SecretPlace]
  hide: [secret: SecretPlace]
  save: [picks: Pick[]]
  /** Only for a backup */
  separate: []
  cancel: []
}>()

const choice = ref<Choice>({ values: {}, entries: [] })
watch(() => differences, () => {
  choice.value = { values: {}, entries: [] }
  // They can be old values now.
  for (const { id, key, side } of [...shown])
    emit('hide', { id, key, side })
})

const canTake = (difference: DifferenceView) => difference.canTake && !copy.needsNewerVersion
const live = computed(() => differences.filter(difference => canTake(difference) && difference.here === 'live'))
const others = computed(() => differences.filter(difference => canTake(difference) && difference.here !== 'live'))
/** What only a newer version can take, and entries with a secret that does not open although the key is right */
const onlyShown = computed(() => {
  const left = differences.filter(difference => !canTake(difference))
  const isDamaged = ({ canTake, there, now }: DifferenceView) => !copy.needsNewerVersion && !canTake && there.canEdit && now?.canEdit !== false
  return [
    {
      about: t('compare.cantTakeAbout'),
      entries: left.filter(difference => !isDamaged(difference)),
    },
    {
      about: t('locked.cantTake'),
      entries: left.filter(isDamaged),
    },
  ].filter(({ entries }) => entries.length)
})

const changes = computed(() => changeCount(differences, choice.value))
const isEverything = computed(() => choice.value.entries.length === others.value.length)
/** The crowded entries of the last try. The choice of now can already be another one. */
const tried = ref<string[]>([])
const problemText = computed(() => problem
  ? compareProblemText(problem, vault, tried.value)
  : undefined)

function save() {
  tried.value = crowded(differences, choice.value).map(({ now, there }) => nameOf(now ?? there))
  emit('save', picksOf(differences, choice.value))
}

function pick(id: string, isWanted: boolean) {
  const { entries } = choice.value
  choice.value.entries = isWanted
    ? [...entries, id]
    : entries.filter(other => other !== id)
}

function find(id: string) {
  return (key: string, side: 'there' | 'here') =>
    shown.find(secret => secret.id === id && secret.key === key && secret.side === side)?.value
}
</script>

<template>
  <Sheet :title="t('compare.title', { kind: copy.kind, vault })" :context="`${vault} · ${copyName(copy.kind, copy.at)}`">
    <Notice v-if="copy.needsNewerVersion" warning :title="t('compare.newer')">
      {{ t('compare.newerAbout') }}
    </Notice>
    <Notice v-else-if="copy.hasUnknown" warning :title="t('compare.unknown')">
      {{ t('compare.unknownAbout') }}
    </Notice>
    <p v-if="!differences.length">
      {{ copy.hasUnknown ? t('compare.newerSame') : t('compare.same', { vault }) }}
    </p>
    <p v-else-if="live.length || others.length">
      {{ t('compare.about', { vault }) }}
    </p>

    <section v-for="difference in live" :key="difference.id" class="grid gap-2.5 border-t pt-4">
      <h2 class="font-650 wrap-anywhere">
        {{ nameOf(difference.now ?? difference.there) }}{{ difference.fields.length === 1 ? ` · ${fieldTitle(difference.fields[0]!)}` : '' }}<LockMark v-if="(difference.now ?? difference.there).locked" class="ml-1.5" />
      </h2>
      <p v-if="difference.there.inTrashSince !== null" class="text-small text-muted-foreground">
        {{ t('compare.trashThere', { date: dateText(difference.there.inTrashSince), vault }) }}
      </p>
      <DifferentFields
        :vault="vault"
        :kind="copy.kind"
        :difference="difference"
        :find="find(difference.id)"
        :back="choice.values[difference.id] ?? []"
        @update:back="keys => choice.values[difference.id] = keys"
        @show="(key, side) => $emit('show', { id: difference.id, key, side })"
        @hide="(key, side) => $emit('hide', { id: difference.id, key, side })"
      />
    </section>

    <section v-if="others.length" :aria-label="t('compare.notInUse')" class="border-t">
      <Button
        v-if="others.length > 1"
        kind="link"
        class="mt-2"
        @click="choice.entries = isEverything ? [] : others.map(({ id }) => id)"
      >
        {{ isEverything ? t('compare.chooseNone') : t('compare.chooseAll', { number: others.length }) }}
      </Button>
      <ul>
        <li v-for="difference in others" :key="difference.id" class="grid gap-3 border-b py-3">
          <Checkbox
            :model-value="choice.entries.includes(difference.id)"
            :label="nameOf(difference.now ?? difference.there)"
            :hint="returnText(difference, vault)"
            @update:model-value="isWanted => pick(difference.id, isWanted)"
          />
          <template v-if="choice.entries.includes(difference.id)">
            <p v-if="difference.here !== 'inTrash' && difference.there.conflicts.length" class="text-small text-muted-foreground">
              {{ t('compare.twoDevices') }}
            </p>
            <DifferentFields
              v-if="difference.here === 'inTrash' && difference.fields.length"
              :vault="vault"
              :kind="copy.kind"
              :difference="difference"
              :find="find(difference.id)"
              :back="choice.values[difference.id] ?? []"
              @update:back="keys => choice.values[difference.id] = keys"
              @show="(key, side) => $emit('show', { id: difference.id, key, side })"
              @hide="(key, side) => $emit('hide', { id: difference.id, key, side })"
            />
          </template>
        </li>
      </ul>
    </section>

    <Notice v-for="{ about, entries } in onlyShown" :key="about" :title="t('compare.cantTake')">
      {{ about }}
      <ul class="mt-1.25 list-disc pl-5">
        <li v-for="{ id, there } in entries" :key="id">
          {{ nameOf(there) }}
        </li>
      </ul>
    </Notice>

    <Problem :title="t('compare.failed')" :text="problemText" />
    <div class="mt-0.5 flex flex-wrap items-center gap-2.5">
      <template v-if="live.length || others.length">
        <Button :loading="working" :disabled="!changes" @click="save">
          {{ changes ? t('compare.save', { number: changes }) : t('compare.saveNone') }}
        </Button>
        <Button kind="quiet" :disabled="working" data-back @click="$emit('cancel')">
          {{ t('common.cancel') }}
        </Button>
      </template>
      <Button v-else data-back @click="$emit('cancel')">
        {{ t('common.done') }}
      </Button>
    </div>
    <div v-if="copy.kind === 'backup'" class="border-t pt-3">
      <Button kind="link" :disabled="working" @click="$emit('separate')">
        {{ t('compare.separate') }}
      </Button>
      <p class="text-small text-muted-foreground">
        {{ t('compare.separateHint') }}
      </p>
    </div>
  </Sheet>
</template>
