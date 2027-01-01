<script setup lang="ts">
import type { Known, SignedIn } from './passkey'
import { onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { canUsePasskeys, create, signIn } from './passkey'
import { onRemembered, recall, remember, useTexts } from './values'

const t = useTexts()

const SAVED = 'y3p-test-passkey'
const isReady = ref(false)
const canUse = ref(true)
const known = shallowRef<Known | null>(null)
const signedIn = shallowRef<SignedIn | null>(null)
const problem = ref<'testPasskeyNone' | 'testPasskeyWrong' | null>(null)
/** While the browser or y3p asks the user */
const waiting = shallowRef<AbortController | null>(null)

let stop: (() => void) | undefined
onMounted(() => {
  canUse.value = canUsePasskeys()
  known.value = recall<Known>(SAVED)
  isReady.value = true
  stop = onRemembered(SAVED, () => {
    known.value = recall<Known>(SAVED)
    signedIn.value = null
    problem.value = null
  })
})
onUnmounted(() => {
  stop?.()
  waiting.value?.abort()
})

async function ask(action: (signal: AbortSignal) => Promise<void>) {
  const asked = new AbortController()
  waiting.value = asked
  problem.value = null
  signedIn.value = null
  try {
    await action(asked.signal)
  }
  catch (error) {
    problem.value = error instanceof DOMException
      ? 'testPasskeyNone'
      : 'testPasskeyWrong'
  }
  finally {
    waiting.value = null
  }
}
function make() {
  return ask(async (signal) => {
    known.value = await create(signal)
    remember(SAVED, known.value)
  })
}
function use() {
  return ask(async (signal) => {
    signedIn.value = await signIn(known.value!, signal)
  })
}
function forget() {
  known.value = null
  signedIn.value = null
  problem.value = null
  remember(SAVED, null)
}
</script>

<template>
  <div class="test">
    <p v-if="!canUse" class="wrong">
      {{ t('testPasskeyOld') }}
    </p>
    <p class="buttons">
      <button v-if="!known" class="main" type="button" :disabled="!isReady || !canUse || !!waiting" @click="make">
        {{ t('testPasskeyCreate') }}
      </button>
      <template v-else>
        <button class="main" type="button" :disabled="!canUse || !!waiting" @click="use">
          {{ t('testPasskeyUse') }}
        </button>
        <button type="button" :disabled="!!waiting" @click="forget">
          {{ t('testAgain') }}
        </button>
      </template>
      <button v-if="waiting" type="button" @click="waiting.abort()">
        {{ t('testCancel') }}
      </button>
    </p>
    <div role="status">
      <p v-if="waiting">
        {{ t('testPasskeyWaiting') }}
      </p>
      <p v-else-if="problem" class="wrong">
        {{ t(problem) }}
      </p>
      <template v-else-if="signedIn">
        <p class="right">
          {{ t('testPasskeySignedIn') }}
        </p>
        <p>{{ t(signedIn.isVerified ? 'testPasskeyVerified' : 'testPasskeyNotVerified') }}</p>
      </template>
      <p v-else-if="known" class="right">
        {{ t(known.isOfY3p ? 'testPasskeyInY3p' : 'testPasskeyElsewhere') }}
      </p>
    </div>
  </div>
</template>
