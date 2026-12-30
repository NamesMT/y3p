<script setup lang="ts">
import { t } from '@local/locales'
import { computed, ref, useId, useTemplateRef, watch } from 'vue'
import { hueName, hues, tileColours } from '../entry/colour'
import EntryTile from '../entry/EntryTile.vue'
import { symbols } from '../entry/symbols'
import { Field, Input, Slider } from '../parts'
import { iconText } from './icon'

/** A symbol, a letter or an emoji, on a colour. `null` is the first letter of the name, and grey. */
defineProps<{ name: string }>()
const icon = defineModel<string | null>('icon', { required: true })
const hue = defineModel<number | null>('hue', { required: true })

const id = useId()
const isSymbol = computed(() => !!icon.value && Object.hasOwn(symbols, icon.value))

const text = ref(isSymbol.value
  ? ''
  : icon.value ?? '')
// After the page is drawn: otherwise the field would keep the letters that are too many.
watch(text, (typed) => {
  const taken = iconText(typed)
  if (typed !== (taken ?? ''))
    text.value = taken ?? ''
  icon.value = taken
}, { flush: 'post' })

const known = (value: number | null) => value === null || hues.some(({ hue }) => hue === value)
const isFree = ref(!known(hue.value))
function choose(value: number | null) {
  isFree.value = false
  hue.value = value
}
function chooseFree() {
  isFree.value = true
  hue.value ??= hues[0]!.hue
}

const root = useTemplateRef('root')
defineExpose({
  focus: () => root.value!.querySelector<HTMLElement>('input:checked')!.focus(),
})

const choice = 'size-8 look-large:size-10.5 relative grid place-items-center rounded-2 hover:bg-card'
const radio = 'absolute inset-0 cursor-pointer appearance-none rounded-2 checked:(border-2 border-foreground)'
const dot = 'size-5 look-large:size-6.5 rounded-full forced-color-adjust-none'
</script>

<!-- Native radio buttons without their own look: the arrow keys and the names come with them. -->
<template>
  <div ref="root" class="flex flex-wrap items-start gap-3.5">
    <EntryTile :entry="{ name, icon, hue }" class="size-15! text-[1.6875rem]!" />
    <div class="min-w-0 flex-1 basis-60">
      <div role="radiogroup" :aria-label="t('field.icon')" class="flex flex-wrap gap-1">
        <span :class="choice">
          <b aria-hidden="true">Aa</b>
          <input :class="radio" type="radio" :name="`${id}-icon`" :aria-label="t('form.letter')" :title="t('form.letter')" :checked="!isSymbol" @change="icon = iconText(text)">
        </span>
        <span v-for="({ label, picture }, key) in symbols" :key="key" :class="choice">
          <component :is="picture" class="size-4.5 look-large:size-6" />
          <input :class="radio" type="radio" :name="`${id}-icon`" :aria-label="t(label)" :title="t(label)" :checked="icon === key" @change="icon = key">
        </span>
      </div>
      <div role="radiogroup" :aria-label="t('field.colour')" class="mt-1.5 flex flex-wrap gap-1">
        <span v-for="one in hues" :key="one.hue" :class="choice">
          <span :class="dot" :style="{ background: tileColours(one.hue).background }" />
          <input :class="radio" type="radio" :name="`${id}-hue`" :aria-label="hueName(one.hue)" :title="hueName(one.hue)" :checked="!isFree && hue === one.hue" @change="choose(one.hue)">
        </span>
        <span :class="choice">
          <span :class="dot" :style="{ background: tileColours(null).background }" />
          <input :class="radio" type="radio" :name="`${id}-hue`" :aria-label="hueName(null)" :title="hueName(null)" :checked="hue === null" @change="choose(null)">
        </span>
        <span :class="choice">
          <span class="bg-[conic-gradient(in_oklch_longer_hue,oklch(0.65_0.15_0),oklch(0.65_0.15_360))]" :class="dot" />
          <input :class="radio" type="radio" :name="`${id}-hue`" :aria-label="t('form.anotherColour')" :title="t('form.anotherColour')" :checked="isFree" @change="chooseFree">
        </span>
      </div>
    </div>
    <Field v-if="!isSymbol" id="entry-letter" :label="t('form.letter')" class="w-full">
      <Input v-model="text" :placeholder="(Array.from(name)[0] ?? '').toUpperCase()" class="max-w-18" />
    </Field>
    <Field v-if="isFree" id="entry-hue" :label="t('field.colour')" class="w-full max-w-90">
      <Slider track="hues" :max="359" :model-value="hue ?? 0" @update:model-value="value => hue = value" />
    </Field>
  </div>
</template>
