<script setup lang="ts">
import { computed, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { setupKey, useSetupKey } from './setup-key'
import { codesAround, fromBase32, useTexts } from './values'

const t = useTexts()
useSetupKey()

// Three ways to fill the same field, one after the other

const ways = ['testPopup', 'testShortcut', 'testQuick'] as const
type Way = typeof ways[number]
const way = ref<Way>('testPopup')
const done = ref<Way[]>([])
const typed = ref('')
const state = shallowRef<'right' | 'wrong' | null>(null)
const next = computed(() => ways.find(way => !done.value.includes(way)))

function choose(name: Way) {
  way.value = name
  typed.value = ''
  state.value = null
}
// Another QR code: all three begin again.
watch(setupKey, () => {
  done.value = []
  choose('testPopup')
})
const field = useTemplateRef('field')
/** The button that was pressed is gone then. */
function goOn(name: Way) {
  choose(name)
  field.value!.focus()
}
async function check() {
  const given = typed.value.replaceAll(/\s/g, '')
  state.value = null
  if (!/^\d{6}$/.test(given))
    return
  const key = setupKey.value
  const isRight = (await codesAround(fromBase32(key))).includes(given)
  // Something else was typed or chosen meanwhile, or there is another QR code.
  if (typed.value.replaceAll(/\s/g, '') !== given || setupKey.value !== key)
    return
  state.value = isRight
    ? 'right'
    : 'wrong'
  if (isRight && !done.value.includes(way.value))
    done.value.push(way.value)
}
</script>

<template>
  <div class="test">
    <div class="ways" role="group" :aria-label="t('testWays')">
      <button v-for="name in ways" :key="name" type="button" :aria-pressed="name === way" @click="choose(name)">
        {{ t(name) }}<svg v-if="done.includes(name)" viewBox="0 0 24 24" role="img" :aria-label="t('testDone')"><path d="M5 13l4 4L19 7" /></svg>
      </button>
    </div>
    <p>{{ t(`${way}About`) }}</p>
    <form @submit.prevent="check">
      <label for="test-code">{{ t('testCode') }}</label>
      <input id="test-code" ref="field" v-model="typed" :disabled="!setupKey" class="digits" autocomplete="one-time-code" inputmode="numeric" maxlength="7" @input="check">
    </form>
    <div role="status">
      <p v-if="state === 'right'" class="right">
        {{ t(next ? 'testCodeRight' : 'testCodeAll') }}
      </p>
      <p v-else-if="state === 'wrong'" class="wrong">
        {{ t('testCodeWrong') }}
      </p>
    </div>
    <button v-if="state === 'right' && next" class="main" type="button" @click="goOn(next)">
      {{ t('testNextWay') }}
    </button>
  </div>
</template>
