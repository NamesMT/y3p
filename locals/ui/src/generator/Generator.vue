<script setup lang="ts">
import type { GeneratorOptions } from './generate'
import { t } from '@local/locales'
import { computed, onBeforeUnmount, onMounted, reactive, ref, useTemplateRef, watch } from 'vue'
import { Button, Checkbox, Dialog, Field, RadioCard, RadioCards, Slider } from '../parts'
import { generate, kinds } from './generate'
import { randomBelow } from './random'

/** Makes a password, and gives it only when the user takes it. */
const emit = defineEmits<{
  use: [password: string]
  /** The user marked it, or a part of it, and copied it. A website may have it, also if it is never used here. */
  copied: [password: string]
}>()
const open = defineModel<boolean>('open', { required: true })

const kind = ref<GeneratorOptions['kind']>('characters')
const length = ref(20)
const words = ref(5)
const chosen = reactive({
  lower: true,
  upper: true,
  digits: true,
  symbols: true,
})
const choices = computed(() => [
  {
    kind: 'lower' as const,
    label: t('generator.lower'),
  },
  {
    kind: 'upper' as const,
    label: t('generator.upper'),
  },
  {
    kind: 'digits' as const,
    label: t('generator.digits'),
  },
  {
    kind: 'symbols' as const,
    label: t('generator.symbols', { symbols: kinds.symbols }),
  },
])
const isLast = computed(() => Object.values(chosen).filter(Boolean).length === 1)

const password = ref('')
function make() {
  password.value = generate(kind.value === 'words'
    ? { kind: 'words', count: words.value }
    : { kind: 'characters', length: length.value, ...chosen }, randomBelow)
}
watch(open, (isOpen) => {
  if (isOpen)
    make()
  else
    password.value = ''
}, { immediate: true })
watch([
  kind,
  length,
  words,
  chosen,
], make)

function take() {
  emit('use', password.value)
  open.value = false
}

const output = useTemplateRef('output')
/** Chrome gives the event to the element where the marked text begins, which may be the title. */
function onCopy() {
  const marked = getSelection()
  const text = output.value?.firstChild
  if (password.value && text && marked && !marked.isCollapsed && marked.containsNode(text, true))
    emit('copied', password.value)
}
onMounted(() => document.addEventListener('copy', onCopy))
onBeforeUnmount(() => document.removeEventListener('copy', onCopy))
</script>

<template>
  <Dialog v-model:open="open" :title="t('generator.title')">
    <p id="generated" ref="output" class="min-h-[4lh] rounded-ctl bg-background p-3.5 text-[calc(var(--text)+0.1875rem)] font-560 wrap-anywhere">
      {{ password }}
    </p>
    <RadioCards v-model="kind" :label="t('generator.madeOf')" class="grid grid-cols-2 gap-3.5">
      <RadioCard plain value="characters" :label="t('generator.characters')" />
      <RadioCard plain value="words" :label="t('generator.words')" :hint="t('generator.wordsHint')" />
    </RadioCards>
    <Field v-if="kind === 'words'" id="words" :label="t('generator.wordsLength', { number: words })">
      <Slider v-model="words" :min="4" :max="10" />
    </Field>
    <template v-else>
      <Field id="length" :label="t('generator.charactersLength', { number: length })">
        <Slider v-model="length" :min="8" :max="64" />
      </Field>
      <div class="grid gap-2.5 sm:grid-cols-2">
        <Checkbox v-for="choice in choices" :key="choice.kind" v-model="chosen[choice.kind]" :label="choice.label" :disabled="isLast && chosen[choice.kind]" />
      </div>
    </template>
    <template #actions>
      <Button @click="take">
        {{ t('generator.use') }}
      </Button>
      <Button kind="quiet" @click="make">
        {{ t('generator.another') }}
      </Button>
    </template>
  </Dialog>
</template>
