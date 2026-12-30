<script setup lang="ts">
import { Button, Field, PageParts, Select, Slider } from '../src/index'
import Preview from './Preview.vue'
import Sample from './Sample.vue'
import { chosen, hues, themeOf } from './theme'

// Every look inside the chosen one, which also tests that a look can stand in another.

const looks = [
  { value: 'calm', label: 'Calm' },
  { value: 'compact', label: 'Compact' },
  { value: 'large', label: 'Large' },
] as const
const modes = [
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
  { value: 'system', label: 'Same as computer' },
] as const

function set(change: Partial<typeof hues.value>) {
  chosen.hues = {
    ...hues.value,
    ...change,
  }
}
</script>

<template>
  <PageParts>
    <main class="grid gap-6 p-6">
      <h1 class="text-title font-650">
        Looks
      </h1>
      <div class="grid max-w-115 gap-4">
        <Field id="look" label="Layout">
          <Select v-model="chosen.look" :options="looks" />
        </Field>
        <Field id="mode" label="Brightness">
          <Select v-model="chosen.mode" :options="modes" />
        </Field>
        <Field id="ground" label="Main colour">
          <Slider track="hues" :max="360" :model-value="hues.ground" @update:model-value="ground => set({ ground })" />
        </Field>
        <Field id="accent" label="Button colour">
          <Slider track="hues" :max="360" :model-value="hues.accent" @update:model-value="accent => set({ accent })" />
        </Field>
        <Field id="strength" label="Colour strength">
          <Slider track="strength" :max="150" :model-value="Math.round(hues.strength * 100)" @update:model-value="value => set({ strength: value / 100 })" />
        </Field>
        <Button id="original" kind="quiet" class="justify-self-start" :disabled="!chosen.hues" @click="chosen.hues = null">
          Original colours
        </Button>
      </div>
      <div class="flex flex-wrap items-start gap-6">
        <template v-for="{ value: look } in looks" :key="look">
          <Preview v-for="mode in (['light', 'dark'] as const)" :id="`${look}-${mode}`" :key="mode" :theme="themeOf(look)" :mode="mode">
            <Sample />
          </Preview>
        </template>
      </div>
    </main>
  </PageParts>
</template>
