<script setup lang="ts">
import { encode } from 'uqr'
import { computed } from 'vue'
import { renewSetupKey, setupKey, useSetupKey } from './setup-key'
import { useTexts } from './values'

const t = useTexts()

useSetupKey()

const code = computed(() => {
  if (!setupKey.value)
    return null
  const { data, size } = encode(`otpauth://totp/y3p%20test:alex?secret=${setupKey.value}&issuer=y3p%20test`, { ecc: 'M', border: 4 })
  return {
    size,
    path: data.flatMap((row, y) => row.flatMap((isDark, x) => isDark
      ? [`M${x} ${y}h1v1h-1z`]
      : [])).join(''),
  }
})
</script>

<template>
  <div class="test">
    <div class="qr">
      <svg v-if="code" :viewBox="`0 0 ${code.size} ${code.size}`" role="img" :aria-label="t('testQr')"><path :d="code.path" /></svg>
    </div>
    <details>
      <summary>{{ t('testNoScan') }}</summary>
      <p>{{ t('testKey') }}</p>
      <dl>
        <dt>{{ t('appName') }}</dt><dd>y3p test</dd>
        <dt>{{ t('appAccount') }}</dt><dd>alex</dd>
        <dt>{{ t('appWebsite') }}</dt><dd>y3p.app</dd>
        <dt>{{ t('appKey') }}</dt><dd>{{ setupKey }}</dd>
      </dl>
      <button type="button" @click="renewSetupKey">
        {{ t('testNewQr') }}
      </button>
    </details>
  </div>
</template>
