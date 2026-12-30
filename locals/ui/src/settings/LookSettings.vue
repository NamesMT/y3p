<script setup lang="ts">
import type { Language } from '@local/locales'
import type { Look, LookChoice } from '../model'
import type { ThemeError } from '../theme'
import { languages, t } from '@local/locales'
import { computed } from 'vue'
import LookCard from '../first-run/LookCard.vue'
import Problem from '../lib/Problem.vue'
import { Button, Field, RadioCard, RadioCards, Select, Slider, Switch } from '../parts'
import { builtInThemes, originalHues } from '../theme'
import { themeOf } from './look'
import { themeErrorText } from './texts'

/** Every change holds at once. The app draws the page with `themeOf`. */
const { hasOpenVault, themeError = null } = defineProps<{
  /** Without one, codes cannot be made visible. */
  hasOpenVault: boolean
  /** Why the last theme file was refused. `null` before each new one. */
  themeError?: ThemeError | null
}>()
defineEmits<{ openTheme: [], saveTheme: [] }>()
const choice = defineModel<LookChoice>('choice', { required: true })
const showCodes = defineModel<boolean>('showCodes', { required: true })

/** `null` is that of Chrome. */
const language = defineModel<Language | null>('language', { default: null })
const languageOptions = computed(() => [
  {
    value: 'system',
    label: t('look.system'),
  },
  ...Object.entries(languages).map(([value, label]) => ({ value, label })),
])

const looks = ['calm', 'compact', 'large'] as const
const modes = computed(() => [
  {
    value: 'light',
    label: t('look.light'),
  },
  {
    value: 'dark',
    label: t('look.dark'),
  },
  {
    value: 'system',
    label: t('look.likeComputer'),
  },
])

/** A file for another look waits until that look is chosen. */
const file = computed(() => choice.value.colours && 'format' in choice.value.colours && choice.value.colours.look === choice.value.look
  ? choice.value.colours
  : null)
const hues = computed(() => choice.value.colours && !('format' in choice.value.colours)
  ? choice.value.colours
  : originalHues[choice.value.look])

const isOriginal = computed(() => themeOf(choice.value) === builtInThemes[choice.value.look])

function change(changes: Partial<LookChoice>) {
  choice.value = {
    ...choice.value,
    ...changes,
  }
}
function tint(changes: Partial<typeof hues.value>) {
  change({
    colours: {
      ...hues.value,
      ...changes,
    },
  })
}
function randomise() {
  tint({
    ground: Math.floor(Math.random() * 360),
    accent: Math.floor(Math.random() * 360),
  })
}
</script>

<template>
  <Field :label="t('look.language')">
    <Select :model-value="language ?? 'system'" :options="languageOptions" @update:model-value="chosen => language = chosen === 'system' ? null : chosen as Language" />
  </Field>
  <div>
    <h3 class="mb-2.5 font-650">
      {{ t('look.layout') }}
    </h3>
    <RadioCards :model-value="choice.look" :label="t('look.layout')" class="flex flex-wrap gap-2.5" @update:model-value="look => change({ look: look as Look })">
      <LookCard v-for="look in looks" :key="look" :look="look" :mode="choice.mode" :theme="themeOf(choice, look)" />
    </RadioCards>
  </div>
  <div>
    <h3 class="mb-2.5 font-650">
      {{ t('look.brightness') }}
    </h3>
    <RadioCards :model-value="choice.mode" :label="t('look.brightness')" class="flex flex-wrap gap-2.5" @update:model-value="mode => change({ mode: mode as LookChoice['mode'] })">
      <RadioCard v-for="{ value, label } in modes" :key="value" :value="value" :label="label" class="flex-[1_1_8rem]" />
    </RadioCards>
  </div>
  <div class="grid gap-3">
    <h3 class="font-650">
      {{ t('look.colours') }}
    </h3>
    <p v-if="file" class="text-small text-muted-foreground wrap-anywhere">
      {{ t('look.fromFile', { name: file.name }) }}
    </p>
    <Field :label="t('look.mainColour')">
      <Slider track="hues" :max="360" :model-value="hues.ground" @update:model-value="ground => tint({ ground })" />
    </Field>
    <Field :label="t('look.buttonColour')">
      <Slider track="hues" :max="360" :model-value="hues.accent" @update:model-value="accent => tint({ accent })" />
    </Field>
    <Field :label="t('look.strength')" :hint="t('look.strengthHint')">
      <Slider track="strength" :max="150" :model-value="Math.round(hues.strength * 100)" :aria-valuetext="t('look.percent', { number: Math.round(hues.strength * 100) })" @update:model-value="strength => tint({ strength: strength / 100 })" />
    </Field>
    <div class="flex flex-wrap gap-2.5">
      <Button @click="randomise">
        {{ t('look.randomise') }}
      </Button>
      <Button kind="quiet" :disabled="isOriginal" @click="change({ colours: null })">
        {{ t('look.original') }}
      </Button>
    </div>
  </div>
  <Switch
    v-model="showCodes"
    :label="t('look.showCodes')"
    :hint="hasOpenVault ? t('look.showCodesHint') : t('look.showCodesLocked')"
    :disabled="!hasOpenVault"
  />
  <div class="grid gap-2.5">
    <h3 class="font-650">
      {{ t('look.file') }}
    </h3>
    <p class="text-small text-muted-foreground">
      {{ t('look.fileAbout') }}
    </p>
    <Problem :title="t('look.notOpened')" :text="themeError ? themeErrorText(themeError) : undefined" />
    <div class="flex flex-wrap gap-2.5">
      <Button kind="quiet" @click="$emit('openTheme')">
        {{ t('look.open') }}
      </Button>
      <Button kind="quiet" @click="$emit('saveTheme')">
        {{ t('look.save') }}
      </Button>
    </div>
  </div>
</template>
