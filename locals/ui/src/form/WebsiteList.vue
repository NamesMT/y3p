<script setup lang="ts">
import type { Website } from '@y3p/core'
import { t } from '@local/locales'
import { X } from '@lucide/vue'
import { computed, reactive, ref, watch } from 'vue'
import { address as websiteText } from '../entry/texts'
import { Button, Field, IconButton, Input, Select } from '../parts'

/** The websites on which an entry can be filled. What stands in the last field is added by `take`. */
const { websiteAddress, canCoverSubdomains } = defineProps<{
  /** The written form of what the user typed, or `null` if that is no address. */
  websiteAddress: (text: string) => string | null
  canCoverSubdomains: (address: string) => boolean | Promise<boolean>
  /** What the app found wrong when it tried to save. */
  error?: string
}>()
const websites = defineModel<Website[]>({ required: true })
/** The address that is not added yet. */
const typed = defineModel<string>('typed', { default: '' })

type Match = 'exact' | 'subdomains'

const match = ref<Match>('exact')
const wrong = ref<string>()
const address = computed(() => websiteAddress(typed.value))

/** What is known about each address so far. */
const covers = reactive(new Map<string, boolean>())
watch(() => [
  ...websites.value.map(({ address }) => address),
  address.value,
], (addresses) => {
  for (const one of addresses) {
    if (one !== null && !covers.has(one)) {
      covers.set(one, false)
      Promise.resolve(canCoverSubdomains(one)).then(can => covers.set(one, can), () => {})
    }
  }
}, { immediate: true })
const canCover = (one: string | null) => one !== null && !!covers.get(one)
function optionsFor(one: string | null) {
  return [
    {
      value: 'exact' as const,
      label: t('form.thisAddress'),
    },
    {
      value: 'subdomains' as const,
      label: t('form.andSubdomains'),
      disabled: !canCover(one),
    },
  ]
}

watch(typed, () => {
  wrong.value = undefined
})
// A longer address may not allow what the first letters did.
watch(() => address.value !== null && !canCover(address.value), (isExact) => {
  if (isExact)
    match.value = 'exact'
})

function change(index: number, subdomains: boolean) {
  websites.value = websites.value.with(index, { ...websites.value[index]!, subdomains })
}
function remove(index: number) {
  websites.value = websites.value.toSpliced(index, 1)
  focusTyped()
}
function focusTyped() {
  document.getElementById('entry-website')?.focus()
}

/** What `take` would add now */
const pending = computed<Website | null>(() => address.value === null || websites.value.some(({ address: other }) => other === address.value)
  ? null
  : { address: address.value, subdomains: match.value === 'subdomains' && canCover(address.value) })

/** Adds what is typed. `false` if it is no address: then the field says so, and keeps the text. */
function take(): boolean {
  if (!typed.value.trim())
    return true
  if (!address.value) {
    wrong.value = /^\s*http:/i.test(typed.value)
      ? t('form.httpsOnly')
      : t('form.enterWebsite')
    return false
  }
  if (!pending.value) {
    wrong.value = t('form.websiteTwice', {
      website: websiteText(address.value),
    })
    return false
  }
  websites.value = [...websites.value, pending.value]
  typed.value = ''
  match.value = 'exact'
  return true
}
function add() {
  if (!typed.value.trim())
    wrong.value = t('form.enterWebsite')
  else
    take()
  focusTyped()
}
defineExpose({ take, pending })
</script>

<template>
  <div role="group" :aria-label="t('field.websites')">
    <template v-if="websites.length">
      <p class="font-semibold" aria-hidden="true">
        {{ t('form.fillOn') }}
      </p>
      <ul class="mb-3">
        <li v-for="(website, i) in websites" :key="website.address" class="flex flex-wrap items-center gap-2 border-b py-1.5">
          <b class="min-w-0 flex-1 basis-40 font-semibold wrap-anywhere">{{ websiteText(website.address) }}</b>
          <div class="max-w-full flex items-center gap-2">
            <Select
              :model-value="website.subdomains && canCover(website.address) ? 'subdomains' : 'exact'"
              :options="optionsFor(website.address)"
              :aria-label="t('form.matchFor', { website: websiteText(website.address) })"
              class="max-w-50 text-small w-auto!"
              @update:model-value="value => change(i, value === 'subdomains')"
            />
            <IconButton :label="t('form.removeWebsite', { website: websiteText(website.address) })" @click="remove(i)">
              <X />
            </IconButton>
          </div>
        </li>
      </ul>
    </template>
    <div class="flex flex-wrap items-start gap-2.5">
      <Field id="entry-website" :label="websites.length ? t('form.anotherWebsite') : t('form.website')" :error="wrong ?? error" class="flex-1 basis-45">
        <Input v-model="typed" placeholder="example.com" inputmode="url" @keydown.enter.stop.prevent="add" />
      </Field>
      <Field id="entry-match" :label="t('form.match')" class="flex-1 basis-45">
        <Select v-model="match" :options="optionsFor(address)" />
      </Field>
    </div>
    <Button v-if="typed.trim()" kind="link" @click="add">
      {{ t('form.addWebsite') }}
    </Button>
  </div>
</template>
