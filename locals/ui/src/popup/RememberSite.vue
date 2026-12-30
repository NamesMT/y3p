<script setup lang="ts">
import type { EntryView } from '../model'
import { t } from '@local/locales'
import { computed, onMounted, onUnmounted, useTemplateRef } from 'vue'
import { address, entryName } from '../entry/texts'
import { speak } from '../lib/speak'
import T from '../lib/T.vue'
import { listParts, listText } from '../lib/texts'
import { Button, Notice } from '../parts'

/**
 * After a code was copied on a website that the entry does not know, or the entry was chosen to be filled there. Filling
 * is all that a yes allows. If the entry is for another website, this one may be a false one, so no is the main answer
 * then, and nothing that was pressed too fast is a yes.
 */
const { entry, website, fills } = defineProps<{
  entry: Pick<EntryView, 'name' | 'websites' | 'canEdit'>
  /** The address of the page that is open */
  website: string
  /** The user wants it filled now: a yes does that, also without remembering the website. The main answer gets the focus. */
  fills?: boolean
}>()
const emit = defineEmits<{ allow: [], once: [], refuse: [] }>()

const question = computed(() => ({
  entry: entryName(entry),
  website: address(website),
}))
const known = computed(() => entry.websites.map(({ address: website }) => address(website)))

const isOfAnother = computed(() => entry.websites.length > 0)

const box = useTemplateRef('box')
let before: Element | null = null
onMounted(() => {
  // The focus goes past the warning, so it is spoken too.
  speak([
    t('popup.allowQuestion', question.value),
    isOfAnother.value && t('popup.entryIsFor', {
      websites: listText(known.value),
    }),
  ].filter(Boolean).join(' '))
  if (fills) {
    before = document.activeElement === document.body
      ? document.querySelector('input[type=search]')
      : document.activeElement
    box.value!.querySelector('button')!.focus()
  }
})
onUnmounted(() => {
  if (before instanceof HTMLElement && document.activeElement === document.body)
    before.focus()
})

/** In milliseconds. A click so soon was meant for the list, which stood here before. */
const TOO_SOON = 700
const since = performance.now()
function answer(yes: 'allow' | 'once') {
  if (isOfAnother.value && performance.now() - since < TOO_SOON)
    return
  if (yes === 'allow')
    emit('allow')
  else
    emit('once')
}
function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    // Otherwise it would close the popup.
    event.preventDefault()
    emit('refuse')
  }
  else if (event.key === 'Enter' && event.repeat) {
    // Still held from the list
    event.preventDefault()
  }
  else if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
    event.preventDefault()
    if (!isOfAnother.value)
      emit('once')
  }
}
</script>

<template>
  <div ref="box" class="max-h-[50%] shrink-0 overflow-y-auto border-t px-edge py-2" @keydown="fills && onKey($event)">
    <Notice role="group" :aria-label="t('popup.allowFilling')">
      <p class="text-foreground font-650">
        <T k="popup.allowQuestion" :v="question">
          <template #entry="{ text }">
            <bdi>{{ text }}</bdi>
          </template>
          <template #website="{ text }">
            <bdi dir="ltr">{{ text }}</bdi>
          </template>
        </T>
      </p>
      <p v-if="entry.websites.length" class="mt-1.25">
        <T k="popup.entryIsFor" :v="{ websites: listText(known) }">
          <template #websites>
            <template v-for="({ type, value }, index) in listParts(known)" :key="index">
              <bdi v-if="type === 'element'" dir="ltr">{{ value }}</bdi><template v-else>
                {{ value }}
              </template>
            </template>
          </template>
        </T>
      </p>
      <template #actions>
        <Button v-if="isOfAnother" @click="$emit('refuse')">
          {{ t('popup.dontAllow') }}
        </Button>
        <Button v-if="entry.canEdit" :kind="isOfAnother ? 'quiet' : 'main'" @click="answer('allow')">
          {{ fills ? t('popup.allowAndFill') : t('popup.allow') }}
        </Button>
        <Button v-if="fills" :kind="isOfAnother || entry.canEdit ? 'quiet' : 'main'" @click="answer('once')">
          {{ t('popup.fillOnce') }}
        </Button>
        <Button v-if="!isOfAnother" kind="quiet" @click="$emit('refuse')">
          {{ t('common.notNow') }}
        </Button>
      </template>
    </Notice>
  </div>
</template>
