<script setup lang="ts">
import type { PlainFormat, PlainParts } from './texts'
import { t } from '@local/locales'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import Problem from '../lib/Problem.vue'
import Sheet from '../lib/Sheet.vue'
import { Button, Field, Notice, RadioCard, RadioCards, SecretInput } from '../parts'

/**
 * A file that anybody can read. First the warning and the master password, then a step of its own that says what
 * the file will have.
 */
const { vault, parts, format, problem, result } = defineProps<{
  vault: string
  /** Only after the master password was right */
  parts: PlainParts | null
  /** The one that was chosen with it */
  format: PlainFormat
  working?: boolean
  /** Nothing before each new try. */
  problem?: string
  /** `saved` only after the file was read back and is the same. */
  result?: { state: 'saved' | 'handed', file: string } | null
}>()
const emit = defineEmits<{
  check: [password: string, format: PlainFormat]
  /** Straight from the click, as Chrome wants it */
  save: []
  /** An encrypted one instead */
  backup: []
  done: []
}>()

const chosen = ref<PlainFormat>(format)
const password = ref('')
const isMissing = ref(false)
watch(password, () => isMissing.value = false)
const form = useTemplateRef('form')
async function focusField() {
  await nextTick()
  form.value?.querySelector('input')?.focus()
}
watch(() => problem, problem => problem && !parts && focusField())
// It has done its work.
watch(() => parts, () => password.value = '')

function check() {
  isMissing.value = !password.value
  if (isMissing.value)
    return focusField()
  emit('check', password.value, chosen.value)
}

/** Entries in a file that is only about a part of them */
const inFile = computed(() => (format === 'csv'
  ? parts?.passwords
  : parts?.codes) ?? 0)
const nothing = computed(() => !!parts && (format === 'json'
  ? !parts.entries && !parts.trash && !parts.leftOut.length
  : !inFile.value))
/** Entries that the file is not about */
const others = computed(() => parts
  ? parts.entries - inFile.value - parts.unreadable.length
  : 0)
const title = computed(() => {
  if (result) {
    return result.state === 'saved'
      ? t('plainExport.saved')
      : t('backup.checkDownloads')
  }
  return parts
    ? nothing.value
      ? t('plainExport.nothing')
      : t('plainExport.question')
    : t('plainExport.title')
})
const nothingText = computed(() => {
  if (parts?.hasUnknown)
    return t('plainExport.nothingReadable', { vault })
  if (format === 'json')
    return t('plainExport.empty', { vault })
  return t(format === 'csv'
    ? 'plainExport.noPasswords'
    : 'plainExport.noCodes', { vault })
})
</script>

<template>
  <Sheet :title="title" :context="t('plainExport.context', { vault })">
    <template v-if="result">
      <p v-if="result.state === 'saved'">
        {{ t('plainExport.savedAbout', { file: result.file }) }}
      </p>
      <p v-else>
        {{ t('plainExport.handedAbout', { file: result.file }) }}
      </p>
      <Notice warning :title="t('plainExport.delete')">
        {{ t('plainExport.deleteAbout') }}
      </Notice>
      <p>{{ t('plainExport.noBackup') }}</p>
    </template>
    <template v-else-if="parts">
      <p v-if="nothing && !parts.unreadable.length">
        {{ nothingText }}
      </p>
      <template v-else-if="!nothing">
        <p v-if="format === 'json'">
          {{ parts.trash ? t('plainExport.allWithTrash', { number: parts.entries, trash: parts.trash }) : t('plainExport.all', { number: parts.entries }) }}
        </p>
        <p v-else-if="format === 'csv'">
          {{ t('plainExport.passwords', { number: parts.passwords }) }}
          <template v-if="others">
            {{ t('plainExport.withoutPassword', { number: others }) }}
          </template>
          {{ t('plainExport.passwordsLack') }}
        </p>
        <p v-else>
          {{ t('plainExport.links', { number: parts.codes }) }}
          <template v-if="others">
            {{ t('plainExport.withoutCode', { number: others }) }}
          </template>
          {{ t('plainExport.linksLack') }}
        </p>
        <p v-if="parts.locked">
          {{ t('locked.inExport', { number: parts.locked }) }}
        </p>
      </template>
      <p v-if="parts.omittedPasskeys">
        {{ t('plainExport.withoutPasskeys', { number: parts.omittedPasskeys }) }}
      </p>
      <p v-if="parts.omittedRecoveryCodes">
        {{ t('plainExport.withoutRecoveryCodes', { number: parts.omittedRecoveryCodes }) }}
      </p>
      <Notice v-if="parts.unreadablePasskeys.length" warning :title="t('plainExport.unreadablePasskeys')">
        <ul class="list-disc pl-5">
          <li v-for="(name, index) in parts.unreadablePasskeys" :key="index">
            {{ name || t('plainExport.unnamed') }}
          </li>
        </ul>
      </Notice>
      <Notice v-if="parts.unreadable.length" warning :title="t('locked.exportLacks')">
        <p>
          {{ t('locked.exportLacksAbout') }}
        </p>
        <ul class="mt-1.5 list-disc pl-5">
          <li v-for="(name, index) in parts.unreadable" :key="index">
            {{ name || t('plainExport.unnamed') }}
          </li>
        </ul>
      </Notice>
      <Notice v-if="parts.leftOut.length || parts.hasUnknown" warning :title="t('plainExport.missing')">
        <p>
          {{ t('plainExport.missingAbout') }}
        </p>
        <ul v-if="parts.leftOut.length" class="mt-1.5 list-disc pl-5">
          <li v-for="(name, index) in parts.leftOut" :key="index">
            {{ name || t('plainExport.unnamed') }}
          </li>
        </ul>
      </Notice>
      <Notice v-if="!nothing" warning :title="t('plainExport.anybody')">
        {{ t('plainExport.anybodyAbout') }}
      </Notice>
    </template>
    <template v-else>
      <Notice warning :title="t('plainExport.warning')">
        {{ t('plainExport.warningAbout') }}
      </Notice>
      <form id="plain-export" ref="form" class="grid gap-4" novalidate @submit.prevent="check">
        <RadioCards v-model="chosen" :label="t('plainExport.what')" class="grid gap-3.5">
          <RadioCard value="json" :label="t('plainExport.json')" :hint="t('plainExport.jsonHint')" />
          <RadioCard value="csv" :label="t('plainExport.csv')" :hint="t('plainExport.csvHint')" />
          <RadioCard value="links" :label="t('plainExport.asLinks')" :hint="t('plainExport.asLinksHint')" />
        </RadioCards>
        <Field :label="t('common.masterPassword')" :hint="t('plainExport.passwordHint')" :error="isMissing ? t('common.typePassword') : undefined">
          <SecretInput v-model="password" />
        </Field>
      </form>
    </template>
    <Problem :title="parts ? t('plainExport.notSaved') : t('plainExport.notExported')" :text="problem" />

    <template #actions>
      <Button v-if="result || nothing" data-back @click="$emit('done')">
        {{ t('common.done') }}
      </Button>
      <template v-else-if="parts">
        <Button kind="quiet" :loading="working" @click="$emit('save')">
          {{ t('plainExport.save') }}
        </Button>
        <Button :disabled="working" data-back @click="$emit('done')">
          {{ t('common.cancel') }}
        </Button>
      </template>
      <template v-else>
        <Button type="submit" form="plain-export" :loading="working">
          {{ t('common.continue') }}
        </Button>
        <Button kind="quiet" :disabled="working" @click="$emit('backup')">
          {{ t('common.exportNow') }}
        </Button>
        <Button kind="link" :disabled="working" data-back @click="$emit('done')">
          {{ t('common.cancel') }}
        </Button>
      </template>
    </template>
  </Sheet>
</template>
