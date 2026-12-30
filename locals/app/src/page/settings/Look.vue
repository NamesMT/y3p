<script setup lang="ts">
import type { ThemeError } from '@local/ui'
import type { Vaults } from '../../vault/client'
import type { WebNotices } from '../web'
import { t } from '@local/locales'
import { Button, LookSettings, readTheme, SpokenProblem, themeOf, toast, writeTheme } from '@local/ui'
import { computed, ref, shallowRef, useTemplateRef } from 'vue'
import { download } from '../../download'
import { platform } from '../../platform'
import { useDeviceSettings } from '../../useDeviceSettings'
import { useLook } from '../../useLook'
import { useLanguageChoice } from '../../useTexts'
import { useSaving } from './change'

const { vaults } = defineProps<{ vaults: Vaults, web?: WebNotices }>()

const { choice: chosen, change } = useLook()
const choice = computed({
  get: () => chosen.value,
  set: change,
})

const { language, change: changeLanguage } = useLanguageChoice()

const { problem, save } = useSaving()
const saved = useDeviceSettings()
const showCodes = computed({
  get: () => saved.value.showCodes,
  set: showCodes => save(() => vaults.changeDeviceSettings({ showCodes })),
})
const hasOpenVault = computed(() => vaults.views.value.some(({ open }) => open))

// Theme files. They come from anybody.

const input = useTemplateRef('input')
const themeError = shallowRef<ThemeError | null>(null)
const isUnread = ref(false)
/** `readTheme` refuses more, and a huge file is not even read. */
const MAX_BYTES = 16 * 1024

function openTheme() {
  themeError.value = null
  isUnread.value = false
  input.value!.click()
}

async function take() {
  const [file] = input.value!.files!
  // Otherwise the same file, after a repair, would be no change.
  input.value!.value = ''
  if (!file)
    return
  if (file.size > MAX_BYTES) {
    themeError.value = { rule: 'size' }
    return
  }
  let text
  try {
    text = await file.text()
  }
  catch {
    isUnread.value = true
    return
  }
  const read = readTheme(text)
  if ('error' in read) {
    themeError.value = read.error
    return
  }
  change({ look: read.theme.look, colours: read.theme })
  toast(t('look.opened'))
}

function saveTheme() {
  const theme = themeOf(chosen.value)
  download(new Blob([
    writeTheme(theme),
  ], { type: 'application/json' }), `y3p-theme-${theme.look}.json`)
}
</script>

<template>
  <SpokenProblem :title="t('settings.notChanged')" :text="problem" />
  <LookSettings
    v-model:choice="choice"
    v-model:show-codes="showCodes"
    :language="language"
    :has-open-vault="hasOpenVault"
    :theme-error="themeError"
    @update:language="chosen => save(() => changeLanguage(chosen))"
    @open-theme="openTheme"
    @save-theme="saveTheme"
  />
  <SpokenProblem :title="t('look.notOpened')" :text="isUnread ? t('look.unread') : undefined" />
  <input ref="input" type="file" accept=".json,application/json" :aria-label="t('look.file')" class="hidden" @change="take">
  <Button v-if="web?.installation.value === 'prompt'" kind="link" class="justify-self-start" @click="web.install()">
    {{ t('web.install') }}
  </Button>
  <Button kind="link" class="justify-self-start" @click="platform.openLicenses()">
    {{ t('look.licences') }}
  </Button>
</template>
