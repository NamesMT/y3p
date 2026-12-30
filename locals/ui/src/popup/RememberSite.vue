<script setup lang="ts">
import type { EntryView } from '../model'
import { t } from '@local/locales'
import { computed, onMounted } from 'vue'
import { address, entryName } from '../entry/texts'
import { speak } from '../lib/speak'
import T from '../lib/T.vue'
import { listParts, listText } from '../lib/texts'
import { Button, Notice } from '../parts'

/**
 * After a code was copied on a website that the entry does not know, or the entry was chosen to be filled there. Filling is all that a yes allows. If the
 * entry is for another website, this one may be a false one, so no is the main answer then.
 */
const { entry, website } = defineProps<{
  entry: Pick<EntryView, 'name' | 'websites'>
  /** The address of the page that is open */
  website: string
  /** A yes fills it at once. */
  fills?: boolean
}>()
defineEmits<{ allow: [], refuse: [] }>()

const question = computed(() => ({
  entry: entryName(entry),
  website: address(website),
}))
const known = computed(() => entry.websites.map(({ address: website }) => address(website)))

onMounted(() => speak(t('popup.allowQuestion', question.value)))
</script>

<template>
  <div class="max-h-[50%] shrink-0 overflow-y-auto border-t px-edge py-2">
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
        <template v-if="entry.websites.length">
          <Button @click="$emit('refuse')">
            {{ t('popup.dontAllow') }}
          </Button>
          <Button kind="quiet" @click="$emit('allow')">
            {{ fills ? t('popup.allowAndFill') : t('popup.allow') }}
          </Button>
        </template>
        <template v-else>
          <Button @click="$emit('allow')">
            {{ fills ? t('popup.allowAndFill') : t('popup.allow') }}
          </Button>
          <Button kind="quiet" @click="$emit('refuse')">
            {{ t('common.notNow') }}
          </Button>
        </template>
      </template>
    </Notice>
  </div>
</template>
