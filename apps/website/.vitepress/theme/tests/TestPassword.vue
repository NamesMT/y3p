<script setup lang="ts">
import { ref, shallowRef } from 'vue'
import { useTexts } from './values'

const t = useTexts()

const account = ref('')
const password = ref('')
const got = shallowRef<{ account: string, length: number } | 'empty' | null>(null)

function check() {
  got.value = account.value && password.value
    ? { account: account.value, length: Array.from(password.value).length }
    : 'empty'
}
function empty() {
  account.value = ''
  password.value = ''
  got.value = null
}
</script>

<template>
  <div class="test">
    <form @submit.prevent="check">
      <label for="test-account">{{ t('testAccount') }}</label>
      <input id="test-account" v-model="account" autocomplete="username" autocapitalize="off" spellcheck="false" @input="got = null">
      <label for="test-password">{{ t('testPassword') }}</label>
      <input id="test-password" v-model="password" type="password" autocomplete="current-password" @input="got = null">
      <p class="buttons">
        <button class="main">
          {{ t('testCheck') }}
        </button>
        <button type="button" @click="empty">
          {{ t('testEmpty') }}
        </button>
      </p>
    </form>
    <div role="status">
      <p v-if="got === 'empty'" class="wrong">
        {{ t('testBoth') }}
      </p>
      <template v-else-if="got">
        <p class="right">
          {{ t('testFilled') }}
        </p>
        <dl>
          <dt>{{ t('testAccount') }}</dt><dd>{{ got.account }}</dd>
          <dt>{{ t('testLength') }}</dt><dd>{{ got.length }}</dd>
        </dl>
      </template>
    </div>
  </div>
</template>
